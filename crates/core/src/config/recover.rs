use std::path::Path;

use toml_edit::{Array, DocumentMut, Item, Value, value};

use super::patch::read;
use super::{CONFIG_FILE, Config, MODEL_FILE_MISSING};
use crate::apps::AppCatalog;
use crate::files::{expire_copies, remove_if_present, reserve_aside, write_atomically};
use crate::log::log;

const PRIVACY_LISTS: [&str; 6] = [
    "blocked_apps",
    "apps_mode",
    "only_apps",
    "memory_skip_apps",
    "memory_unused_apps",
    "private_titles",
];
const REASON_CHARS: usize = 140;
const NOT_KEPT: &str = "an entry could not be kept, add it again in Settings";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ignored {
    pub key: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Recovered {
    pub config: Config,
    pub ignored: Vec<Ignored>,
    pub unreadable: Option<String>,
}

fn last_line(message: &str) -> String {
    message
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(REASON_CHARS)
        .collect()
}

fn single(key: &str, item: &Item) -> String {
    let mut document = DocumentMut::new();
    document.insert(key, item.clone());
    document.to_string()
}

fn joined(entries: &[(String, Item)]) -> String {
    let mut document = DocumentMut::new();
    for (key, item) in entries {
        document.insert(key, item.clone());
    }
    document.to_string()
}

impl Recovered {
    fn with_model_file_checked(mut self) -> Self {
        if self
            .config
            .model_path
            .as_deref()
            .is_some_and(|path| !path.is_file())
        {
            self.config.model_path = None;
            self.ignored.push(Ignored {
                key: "model_path".to_string(),
                reason: MODEL_FILE_MISSING.to_string(),
            });
        }
        self
    }

    pub fn is_clean(&self) -> bool {
        self.ignored.is_empty() && self.unreadable.is_none()
    }

    pub fn locked(&self) -> bool {
        self.unreadable.is_some()
            || self
                .ignored
                .iter()
                .any(|ignored| PRIVACY_LISTS.contains(&ignored.key.as_str()))
    }

    pub fn keys(&self) -> Vec<&str> {
        self.ignored
            .iter()
            .map(|ignored| ignored.key.as_str())
            .collect()
    }

    pub fn notice(&self) -> Option<String> {
        if let Some(reason) = &self.unreadable {
            return Some(format!(
                "{CONFIG_FILE} could not be read ({reason}). Pith is paused until the file is fixed or reset."
            ));
        }
        if self.ignored.is_empty() {
            return None;
        }
        let list: Vec<String> = self
            .ignored
            .iter()
            .map(|ignored| format!("{} ({})", ignored.key, ignored.reason.trim_end_matches('.')))
            .collect();
        let tail = if self.locked() {
            "Pith is paused until it is fixed."
        } else {
            "Pith uses the default for each."
        };
        Some(format!(
            "{CONFIG_FILE} has settings Pith could not use: {}. {tail}",
            list.join("; ")
        ))
    }
}

impl Config {
    pub fn recover(source: &str, apps: &'static AppCatalog) -> Recovered {
        Self::recover_unchecked(source, apps).with_model_file_checked()
    }

    pub(crate) fn recover_unchecked(source: &str, apps: &'static AppCatalog) -> Recovered {
        if let Ok(config) = Self::parsed(source, apps) {
            return Recovered {
                config,
                ignored: Vec::new(),
                unreadable: None,
            };
        }
        let document: DocumentMut = match source.parse() {
            Ok(document) => document,
            Err(error) => return Self::unreadable(error.message(), apps),
        };
        let mut ignored = Vec::new();
        let mut kept: Vec<(String, Item)> = Vec::new();
        for (key, item) in document.iter() {
            match toml_edit::de::from_str::<Self>(&single(key, item)) {
                Ok(_) => kept.push((key.to_string(), item.clone())),
                Err(error) => ignored.push(Ignored {
                    key: key.to_string(),
                    reason: last_line(&error.to_string()),
                }),
            }
        }
        let config = loop {
            match Self::parsed(&joined(&kept), apps) {
                Ok(config) => break config,
                Err(_) if kept.is_empty() => break Self::with_apps(apps),
                Err(error) => {
                    let (key, _) = kept.remove(Self::culprit(&kept, apps));
                    ignored.push(Ignored {
                        key,
                        reason: last_line(&error),
                    });
                }
            }
        };
        let mut recovered = Recovered {
            config,
            ignored,
            unreadable: None,
        };
        if recovered.locked() {
            recovered.config.enabled = false;
        }
        recovered
    }

    fn culprit(kept: &[(String, Item)], apps: &'static AppCatalog) -> usize {
        let fixes = |skipped: &usize| {
            let rest: Vec<(String, Item)> = kept
                .iter()
                .enumerate()
                .filter(|(index, _)| index != skipped)
                .map(|(_, entry)| entry.clone())
                .collect();
            Self::parsed(&joined(&rest), apps).is_ok()
        };
        let wrong_alone = |index: &usize| {
            let (key, item) = &kept[*index];
            Self::parsed(&single(key, item), apps).is_err()
        };
        (0..kept.len())
            .rev()
            .find(fixes)
            .or_else(|| (0..kept.len()).rev().find(wrong_alone))
            .unwrap_or(kept.len() - 1)
    }

    pub(crate) fn unreadable(reason: &str, apps: &'static AppCatalog) -> Recovered {
        Recovered {
            config: Self {
                enabled: false,
                ..Self::with_apps(apps)
            },
            ignored: Vec::new(),
            unreadable: Some(last_line(reason)),
        }
    }

    pub fn load_recovering(path: &Path, apps: &'static AppCatalog) -> Recovered {
        expire_copies(path);
        match read(path) {
            Ok(Some(source)) => Self::recover(&source, apps),
            Ok(None) => {
                let config = Self::with_apps(apps);
                let _ = write_atomically(path, &config.to_toml());
                Recovered {
                    config,
                    ignored: Vec::new(),
                    unreadable: None,
                }
            }
            Err(reason) => Self::unreadable(&reason, apps),
        }
    }

    fn keep_texts(document: &mut DocumentMut, key: &str, apps: &'static AppCatalog) -> bool {
        let Some(item) = document.get(key) else {
            return true;
        };
        let (kept, whole): (Array, bool) = match item.as_value() {
            Some(Value::String(text)) => (Array::from_iter([text.value().as_str()]), true),
            Some(Value::Array(list)) => {
                let kept: Array = list.iter().filter_map(Value::as_str).collect();
                let whole = kept.len() == list.len();
                (kept, whole)
            }
            _ => (Array::new(), false),
        };
        let list = Item::Value(Value::Array(kept));
        if Self::parsed(&single(key, &list), apps).is_ok() {
            document.insert(key, list);
            whole
        } else {
            document.remove(key);
            false
        }
    }

    fn reset_text(
        source: &str,
        recovered: &Recovered,
        apps: &'static AppCatalog,
    ) -> (String, Vec<String>) {
        let mut lost: Vec<String> = Vec::new();
        let parsed = source.parse::<DocumentMut>();
        let mut document = match (&recovered.unreadable, parsed) {
            (None, Ok(document)) => document,
            _ => {
                lost.extend(
                    PRIVACY_LISTS
                        .iter()
                        .filter(|key| source.contains(**key))
                        .map(|key| (*key).to_string()),
                );
                Self::with_apps(apps).to_toml().parse().unwrap_or_default()
            }
        };
        for ignored in &recovered.ignored {
            let key = ignored.key.as_str();
            if !PRIVACY_LISTS.contains(&key) {
                document.remove(key);
            } else if !Self::keep_texts(&mut document, key, apps) {
                lost.push(key.to_string());
            }
        }
        if !lost.is_empty() {
            document.insert("enabled", value(false));
        }
        (document.to_string(), lost)
    }

    pub fn repair(path: &Path, apps: &'static AppCatalog) -> Result<Recovered, String> {
        let Some(source) = read(path)? else {
            return Ok(Self::load_recovering(path, apps));
        };
        let recovered = Self::recover(&source, apps);
        if recovered.is_clean() {
            return Ok(recovered);
        }
        let (text, lost) = Self::reset_text(&source, &recovered, apps);
        let backup = reserve_aside(path);
        let original = std::fs::read(path).map_err(|error| error.to_string())?;
        std::fs::write(&backup, original).map_err(|error| error.to_string())?;
        if let Err(error) = write_atomically(path, &text) {
            if let Err(removed) = remove_if_present(&backup) {
                log(&format!("{CONFIG_FILE} copy not removed: {removed}"));
            }
            return Err(error.to_string());
        }
        log(&format!(
            "{CONFIG_FILE} repaired; the earlier file is kept next to it as a .bad copy"
        ));
        let mut repaired = Self::recover(&text, apps);
        if !lost.is_empty() {
            repaired.config.enabled = false;
        }
        repaired.ignored.extend(lost.into_iter().map(|key| Ignored {
            key,
            reason: NOT_KEPT.to_string(),
        }));
        Ok(repaired)
    }
}
