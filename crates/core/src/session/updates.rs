use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::stored::write_atomically;
use crate::log;

const FILE: &str = "updates.toml";
const CHECK_EVERY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckResult<'a> {
    UpToDate,
    Available(&'a str),
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOrigin {
    Weekly,
    Manual,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    checked: Option<u64>,
    notified: Option<String>,
}

pub struct UpdateWatch {
    path: Option<PathBuf>,
    record: Record,
    retry_at: Option<SystemTime>,
    running: bool,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl UpdateWatch {
    pub fn open(dir: Option<&std::path::Path>) -> Self {
        let path = dir.map(|dir| dir.join(FILE));
        let record = path
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| toml_edit::de::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path,
            record,
            retry_at: None,
            running: false,
        }
    }

    pub fn due(&self, now: SystemTime) -> bool {
        let waiting = self.retry_at.is_some_and(|at| now < at);
        let fresh = self
            .record
            .checked
            .map(|checked| UNIX_EPOCH + Duration::from_secs(checked))
            .and_then(|checked| now.duration_since(checked).ok())
            .is_some_and(|age| age < CHECK_EVERY);
        !self.running && !waiting && !fresh
    }

    pub fn begin(&mut self) {
        self.running = true;
    }

    pub fn finished(&mut self, now: SystemTime, result: CheckResult, origin: CheckOrigin) -> bool {
        if origin == CheckOrigin::Weekly {
            self.running = false;
        }
        let version = match result {
            CheckResult::Failed => {
                self.retry_at = now.checked_add(RETRY_AFTER);
                return false;
            }
            CheckResult::UpToDate => None,
            CheckResult::Available(version) => Some(version),
        };
        self.retry_at = None;
        self.record.checked = Some(seconds(now));
        let announce =
            version.is_some_and(|version| self.record.notified.as_deref() != Some(version));
        if announce {
            self.record.notified = version.map(str::to_string);
        }
        self.save();
        announce
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let Ok(text) = toml_edit::ser::to_string_pretty(&self.record) else {
            return;
        };
        if let Err(error) = write_atomically(path, &text) {
            log(&format!("update check state not saved: {error}"));
        }
    }
}
