use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Forgetting, Item, Kind, MAX_BYTES, MAX_ITEMS, Note, RETENTION, SAVED_PER_WINDOW};
use crate::files::{
    ASIDE_KEPT, check_version, erase_owned, expire_asides, lenient, open_sealed, owns,
    remove_asides, save_sealed,
};
use crate::log::log;
use crate::vault::Vault;
use crate::{AppCatalog, Config};

const VERSION: u32 = 1;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default, deserialize_with = "lenient")]
    item: Vec<Item>,
    #[serde(default, deserialize_with = "lenient")]
    gone: Vec<Gone>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Gone {
    key: String,
    at: u64,
}

fn fingerprint(key: &str) -> String {
    let hash = key.bytes().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    });
    format!("{hash:016x}")
}

pub(super) fn is_store_file(store: &Path, target: &Path) -> bool {
    owns(store, target)
}

pub struct MemoryStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    items: Vec<Item>,
    gone: Vec<Gone>,
    dirty: bool,
}

fn parse(source: &str) -> Result<Document, String> {
    let document: Document = toml_edit::de::from_str(source).map_err(|error| error.to_string())?;
    check_version(document.version, VERSION, "memory")?;
    Ok(document)
}

fn render(items: &[Item], gone: &[Gone]) -> Result<String, String> {
    let document = Document {
        version: VERSION,
        item: items.to_vec(),
        gone: gone.to_vec(),
    };
    toml_edit::ser::to_string_pretty(&document).map_err(|error| error.to_string())
}

impl MemoryStore {
    pub fn open(path: PathBuf, vault: Box<dyn Vault>, now: u64) -> Result<Self, String> {
        let document = open_sealed(&path, vault.as_ref(), parse)?.unwrap_or(Document {
            version: VERSION,
            item: Vec::new(),
            gone: Vec::new(),
        });
        let mut store = Self {
            path,
            vault,
            items: document.item,
            gone: document.gone,
            dirty: false,
        };
        store.trim(now);
        Ok(store)
    }

    pub fn owns(&self, target: &Path) -> bool {
        is_store_file(&self.path, target)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn fresh(&self, now: u64) -> Vec<Item> {
        self.items
            .iter()
            .filter(|item| item.fresh(now))
            .cloned()
            .collect()
    }

    pub fn expire(&mut self, now: u64) -> Result<bool, String> {
        let before = self.items.len();
        self.trim(now);
        expire_asides(&self.path, ASIDE_KEPT);
        let expired = self.items.len() != before;
        self.flush()?;
        Ok(expired)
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

    pub fn forget(&mut self, text: &str, now: u64) -> Result<bool, String> {
        let scope = Forgetting::Text(vec![text.to_string()]);
        self.forget_by(&scope, &AppCatalog::EMPTY, now)
    }

    pub fn forget_by(
        &mut self,
        scope: &Forgetting,
        apps: &AppCatalog,
        now: u64,
    ) -> Result<bool, String> {
        let mut keys = scope.text_keys();
        keys.extend(
            self.items
                .iter()
                .filter(|item| item.kind == Kind::Saw && scope.covers_item(apps, item, now))
                .map(Item::key),
        );
        for key in keys {
            self.tombstone(&key, now);
        }
        let changed =
            self.change(|items| items.retain(|item| !scope.covers_item(apps, item, now)))?;
        remove_asides(&self.path, false);
        Ok(changed)
    }

    fn tombstone(&mut self, key: &str, now: u64) {
        let print = fingerprint(key);
        self.gone.retain(|gone| gone.key != print);
        self.gone.push(Gone {
            key: print,
            at: now,
        });
        self.dirty = true;
    }

    pub fn forget_excluded(&mut self, config: &Config) -> Result<bool, String> {
        let changed = self.change(|items| {
            items.retain(|item| {
                !config.is_blocked(&item.app)
                    && config.remembers(&item.app)
                    && !config.hides_title(&item.title)
                    && !config.hides_title(&item.full_title)
            })
        })?;
        if changed {
            remove_asides(&self.path, false);
        }
        Ok(changed)
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.items.clear();
        self.gone.clear();
        self.dirty = false;
        erased
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let text = render(&self.items, &self.gone)?;
        save_sealed(&self.path, self.vault.as_ref(), &text)?;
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
        let print = fingerprint(&key);
        let deleted = self.gone.iter().any(|gone| gone.key == print);
        if item.kind == Kind::Saw && (known.is_some() || deleted) {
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
        self.items.retain(|item| item.fresh(now));
        let expired = before - self.items.len();
        self.gone.retain(|gone| gone.at >= oldest);
        let surplus = self.gone.len().saturating_sub(MAX_ITEMS);
        self.gone.drain(..surplus);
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
