use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::files::{
    ASIDE_KEPT, FUTURE_SLACK, check_version, erase_owned, expire_asides, lenient, open_sealed,
    remove_live, save_sealed,
};
use crate::memory::RETENTION;
use crate::vault::Vault;

const VERSION: u32 = 1;
const MAX_MARKS: usize = 1000;

#[derive(Clone, Serialize, Deserialize)]
struct Mark {
    key: String,
    at: u64,
}

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default, deserialize_with = "lenient")]
    mark: Vec<Mark>,
}

pub struct WaitingStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    marks: Vec<Mark>,
    dirty: bool,
}

fn parse(source: &str) -> Result<Document, String> {
    let document: Document = toml_edit::de::from_str(source).map_err(|error| error.to_string())?;
    check_version(document.version, VERSION, "waiting")?;
    Ok(document)
}

impl WaitingStore {
    pub const FILE: &str = "waiting.bin";

    pub fn open(path: PathBuf, vault: Box<dyn Vault>, now: u64) -> Result<Self, String> {
        let document = open_sealed(&path, vault.as_ref(), parse)?;
        let mut store = Self {
            path,
            vault,
            marks: document.map_or_else(Vec::new, |document| document.mark),
            dirty: false,
        };
        store.trim(now);
        Ok(store)
    }

    pub fn is_marked(&self, key: &str) -> bool {
        self.marks.iter().any(|mark| mark.key == key)
    }

    pub fn mark(&mut self, key: &str, now: u64) -> Result<(), String> {
        if !self.is_marked(key) {
            self.marks.push(Mark {
                key: key.to_string(),
                at: now,
            });
            self.dirty = true;
            self.trim(now);
        }
        self.flush()
    }

    pub fn expire(&mut self, now: u64) -> Result<(), String> {
        self.trim(now);
        expire_asides(&self.path, ASIDE_KEPT);
        self.flush()
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.marks.clear();
        self.dirty = false;
        erased
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        if self.marks.is_empty() {
            remove_live(&self.path)?;
        } else {
            let document = Document {
                version: VERSION,
                mark: self.marks.clone(),
            };
            let text =
                toml_edit::ser::to_string_pretty(&document).map_err(|error| error.to_string())?;
            save_sealed(&self.path, self.vault.as_ref(), &text)?;
        }
        self.dirty = false;
        Ok(())
    }

    fn trim(&mut self, now: u64) {
        let oldest = now.saturating_sub(RETENTION.as_secs());
        let newest = now.saturating_add(FUTURE_SLACK.as_secs());
        let before = self.marks.len();
        self.marks
            .retain(|mark| (oldest..=newest).contains(&mark.at));
        let surplus = self.marks.len().saturating_sub(MAX_MARKS);
        self.marks.drain(..surplus);
        if self.marks.len() != before {
            self.dirty = true;
        }
    }
}
