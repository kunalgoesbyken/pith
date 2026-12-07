use std::path::Path;

use toml_edit::{DocumentMut, Item};

use super::Config;
use super::stored::{read, reserve_aside, write_atomically};
use crate::apps::AppCatalog;
use crate::log::log;

const PRIVACY_LISTS: [&str; 3] = ["blocked_apps", "memory_skip_apps", "memory_unused_apps"];
const REASON_CHARS: usize = 140;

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
                "config.toml could not be read ({reason}). Pith is paused until the file is fixed or reset."
            ));
        }
        if self.ignored.is_empty() {
            return None;
        }
        let list: Vec<String> = self
            .ignored
            .iter()
            .map(|ignored| format!("{} ({})", ignored.key, ignored.reason))
            .collect();
        let tail = if self.locked() {
            "Pith is paused until it is fixed."
        } else {
            "Pith uses the default for each."
        };
        Some(format!(
            "config.toml has settings Pith could not use: {}. {tail}",
            list.join("; ")
        ))
    }
}

impl Config {
    pub fn recover(source: &str, apps: &'static AppCatalog) -> Recovered {
        if let Ok(config) = Self::from_toml(source, apps) {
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
        let defaults = Self::with_apps(apps);
        let mut ignored = Vec::new();
        let mut usable: Vec<(String, Item)> = Vec::new();
        for (key, item) in document.iter() {
            match Self::from_toml(&single(key, item), apps) {
                Ok(config) if config == defaults => {}
                Ok(_) => usable.push((key.to_string(), item.clone())),
                Err(error) => ignored.push(Ignored {
                    key: key.to_string(),
                    reason: last_line(&error),
                }),
            }
        }
        let mut accepted: Vec<(String, Item)> = Vec::new();
        if Self::from_toml(&joined(&usable), apps).is_ok() {
            accepted = usable;
        } else {
            for entry in usable {
                accepted.push(entry);
                if let Err(error) = Self::from_toml(&joined(&accepted), apps) {
                    let (key, _) = accepted.pop().unwrap_or_default();
                    ignored.push(Ignored {
                        key,
                        reason: last_line(&error),
                    });
                }
            }
        }
        let config = Self::from_toml(&joined(&accepted), apps).unwrap_or(defaults);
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

    pub fn repair(path: &Path, apps: &'static AppCatalog) -> Result<Recovered, String> {
        let Some(source) = read(path)? else {
            return Ok(Self::load_recovering(path, apps));
        };
        let recovered = Self::recover(&source, apps);
        if recovered.is_clean() {
            return Ok(recovered);
        }
        let backup = reserve_aside(path);
        std::fs::copy(path, &backup).map_err(|error| error.to_string())?;
        let text = match (&recovered.unreadable, source.parse::<DocumentMut>()) {
            (None, Ok(mut document)) => {
                for key in recovered.keys() {
                    document.remove(key);
                }
                document.to_string()
            }
            _ => Self::with_apps(apps).to_toml(),
        };
        write_atomically(path, &text).map_err(|error| error.to_string())?;
        log("config.toml repaired; the earlier file is kept next to it as a .bad copy");
        Ok(Self::recover(&text, apps))
    }
}
