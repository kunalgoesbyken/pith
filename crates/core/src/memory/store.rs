use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Item, Kind, MAX_BYTES, MAX_ITEMS, Note, RETENTION, SAVED_PER_WINDOW};
use crate::Config;
use crate::config::stored::{aside_path, remove_if_present, set_aside, write_private};
use crate::log::log;
use crate::style::Vault;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default)]
    item: Vec<Item>,
}

pub struct MemoryStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    items: Vec<Item>,
    dirty: bool,
}

fn parse(source: &str) -> Result<Vec<Item>, String> {
    let document: Document = toml_edit::de::from_str(source).map_err(|error| error.to_string())?;
    if document.version != VERSION {
        return Err(format!("unknown memory version {}", document.version));
    }
    Ok(document.item)
}

fn unseal(vault: &dyn Vault, bytes: &[u8]) -> Result<Vec<Item>, String> {
    let plain = vault.open(bytes)?;
    parse(std::str::from_utf8(&plain).map_err(|error| error.to_string())?)
}

fn render(items: &[Item]) -> Result<String, String> {
    let document = Document {
        version: VERSION,
        item: items.to_vec(),
    };
    toml_edit::ser::to_string_pretty(&document).map_err(|error| error.to_string())
}

impl MemoryStore {
    pub fn open(path: PathBuf, vault: Box<dyn Vault>, now: u64) -> Result<Self, String> {
        let items = match std::fs::read(&path) {
            Ok(bytes) => unseal(vault.as_ref(), &bytes).or_else(|_| {
                set_aside(&path)?;
                Ok::<_, String>(Vec::new())
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.to_string()),
        };
        let mut store = Self {
            path,
            vault,
            items,
            dirty: false,
        };
        store.trim(now);
        Ok(store)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn add(&mut self, notes: Vec<Note>, now: u64) -> bool {
        let mut changed = false;
        for note in notes {
            changed |= self.insert(note.at(now));
        }
        if changed {
            self.dirty = true;
            self.trim(now);
        }
        changed
    }

    pub fn forget(&mut self, text: &str) -> Result<bool, String> {
        let key = Item::key_of(text);
        self.change(|items| items.retain(|item| item.key() != key))
    }

    pub fn forget_excluded(&mut self, config: &Config) -> Result<bool, String> {
        self.change(|items| {
            items.retain(|item| !config.is_blocked(&item.app) && config.remembers(&item.app))
        })
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let kept = remove_if_present(&aside_path(&self.path));
        let erased = remove_if_present(&self.path).and(kept);
        self.items.clear();
        self.dirty = false;
        erased
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let sealed = self.vault.seal(render(&self.items)?.as_bytes())?;
        write_private(&self.path, &sealed).map_err(|error| error.to_string())?;
        self.dirty = false;
        Ok(())
    }

    fn change(&mut self, edit: impl FnOnce(&mut Vec<Item>)) -> Result<bool, String> {
        let before = self.items.len();
        edit(&mut self.items);
        let changed = self.items.len() != before;
        self.dirty |= changed;
        self.flush()?;
        Ok(changed)
    }

    fn insert(&mut self, item: Item) -> bool {
        let key = item.key();
        let known = self.items.iter().position(|kept| kept.key() == key);
        if known.is_some() && item.kind == Kind::Saw {
            return false;
        }
        if let Some(index) = known {
            self.items.remove(index);
        }
        let window = (item.app.clone(), item.title.clone());
        let kind = item.kind;
        self.items.push(item);
        if kind == Kind::Saw {
            self.limit_window(&window);
        }
        true
    }

    fn limit_window(&mut self, window: &(String, String)) {
        let saved: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.kind == Kind::Saw && item.app == window.0 && item.title == window.1
            })
            .map(|(index, _)| index)
            .collect();
        let extra = saved.len().saturating_sub(SAVED_PER_WINDOW);
        for index in saved.into_iter().take(extra).rev() {
            self.items.remove(index);
        }
    }

    fn trim(&mut self, now: u64) {
        let oldest = now.saturating_sub(RETENTION.as_secs());
        let before = self.items.len();
        self.items.retain(|item| item.at >= oldest);
        let expired = before - self.items.len();
        let mut bytes: usize = self.items.iter().map(Item::bytes).sum();
        let mut over = 0;
        while !self.items.is_empty() && (self.items.len() > MAX_ITEMS || bytes > MAX_BYTES) {
            bytes -= self.items.remove(0).bytes();
            over += 1;
        }
        if expired + over > 0 {
            self.dirty = true;
            log(&format!(
                "memory trimmed: {expired} expired, {over} over the limit"
            ));
        }
    }
}
