use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Entry, Kind, MAX_ENTRIES, RETENTION_DAYS};
use crate::config::stored::{
    ASIDE_KEPT, FUTURE_SLACK, erase_owned, expire_asides, open_sealed, remove_asides, remove_live,
    write_private,
};
use crate::style::Vault;

const VERSION: u32 = 1;
const MAX_BYTES: usize = 384 * 1024;
const MAX_LINK_CHARS: usize = 2048;
const DAY: u64 = 24 * 60 * 60;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default)]
    calendar: String,
    #[serde(default)]
    synced: Vec<Synced>,
    #[serde(default)]
    entry: Vec<Entry>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Synced {
    kind: Kind,
    at: u64,
}

pub struct SourceStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    calendar: String,
    synced: Vec<Synced>,
    entries: Vec<Entry>,
    dirty: bool,
}

fn parse(source: &str) -> Result<Document, String> {
    let document: Document = toml_edit::de::from_str(source).map_err(|error| error.to_string())?;
    if document.version != VERSION {
        return Err(format!("unknown sources version {}", document.version));
    }
    Ok(document)
}

fn empty() -> Document {
    Document {
        version: VERSION,
        calendar: String::new(),
        synced: Vec::new(),
        entry: Vec::new(),
    }
}

impl SourceStore {
    pub fn open(path: PathBuf, vault: Box<dyn Vault>, now: u64) -> Result<Self, String> {
        let document = open_sealed(&path, vault.as_ref(), parse)?.unwrap_or_else(empty);
        let mut store = Self {
            path,
            vault,
            calendar: document.calendar,
            synced: document.synced,
            entries: document.entry,
            dirty: false,
        };
        store.trim(now);
        Ok(store)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn calendar(&self) -> &str {
        &self.calendar
    }

    pub fn synced(&self, kind: Kind) -> Option<u64> {
        self.synced
            .iter()
            .find(|known| known.kind == kind)
            .map(|known| known.at)
    }

    pub fn count(&self, kind: Kind, now: u64) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.kind == kind && !entry.expired(now))
            .count()
    }

    pub fn expire(&mut self, now: u64) -> Result<bool, String> {
        self.trim(now);
        expire_asides(&self.path, ASIDE_KEPT);
        let expired = self.dirty;
        self.flush()?;
        Ok(expired)
    }

    pub fn set_calendar(&mut self, link: &str) -> Result<(), String> {
        let link: String = link.trim().chars().take(MAX_LINK_CHARS).collect();
        if link != self.calendar {
            self.calendar = link;
            self.dirty = true;
        }
        self.flush()
    }

    pub fn replace(&mut self, kind: Kind, entries: Vec<Entry>, now: u64) -> Result<(), String> {
        self.entries.retain(|entry| entry.kind != kind);
        self.entries
            .extend(entries.into_iter().filter(|entry| entry.kind == kind));
        self.synced.retain(|known| known.kind != kind);
        self.synced.push(Synced { kind, at: now });
        self.dirty = true;
        self.trim(now);
        self.flush()
    }

    pub fn clear(&mut self, kind: Kind) -> Result<(), String> {
        self.entries.retain(|entry| entry.kind != kind);
        self.synced.retain(|known| known.kind != kind);
        self.dirty = true;
        self.flush()?;
        remove_asides(&self.path);
        Ok(())
    }

    pub fn forget(&mut self, kind: Kind) -> Result<(), String> {
        if kind == Kind::Calendar {
            self.calendar.clear();
        }
        self.clear(kind)
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.entries.clear();
        self.synced.clear();
        self.calendar.clear();
        self.dirty = false;
        erased
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        if self.entries.is_empty() && self.calendar.is_empty() && self.synced.is_empty() {
            remove_live(&self.path)?;
            self.dirty = false;
            return Ok(());
        }
        let document = Document {
            version: VERSION,
            calendar: self.calendar.clone(),
            synced: self.synced.clone(),
            entry: self.entries.clone(),
        };
        let text =
            toml_edit::ser::to_string_pretty(&document).map_err(|error| error.to_string())?;
        let sealed = self.vault.seal(text.as_bytes())?;
        write_private(&self.path, &sealed).map_err(|error| error.to_string())?;
        self.dirty = false;
        Ok(())
    }

    fn trim(&mut self, now: u64) {
        let stale = now.saturating_sub(RETENTION_DAYS.unsigned_abs() * DAY);
        let ahead = now.saturating_add(FUTURE_SLACK.as_secs());
        let current = |at: u64| (stale..=ahead).contains(&at);
        let kinds: Vec<Kind> = self
            .synced
            .iter()
            .filter(|known| !current(known.at))
            .map(|known| known.kind)
            .collect();
        let before = (self.entries.len(), self.synced.len());
        self.entries
            .retain(|entry| !entry.expired(now) && !kinds.contains(&entry.kind));
        self.synced.retain(|known| current(known.at));
        self.entries.truncate(MAX_ENTRIES * Kind::ALL.len());
        let mut bytes: usize = self.entries.iter().map(Entry::bytes).sum();
        while bytes > MAX_BYTES && !self.entries.is_empty() {
            bytes -= self.entries.remove(0).bytes();
        }
        if (self.entries.len(), self.synced.len()) != before {
            self.dirty = true;
        }
    }
}
