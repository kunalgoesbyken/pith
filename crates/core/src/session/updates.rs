use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::civil::{SECONDS_PER_DAY, SECONDS_PER_HOUR};
use crate::files::write_atomically;
use crate::log;

const FILE: &str = "updates.toml";
const CHECK_EVERY: Duration = Duration::from_secs(SECONDS_PER_DAY);
pub const POLL_EVERY: Duration = Duration::from_secs(SECONDS_PER_HOUR);
const STARTUP_GAP: Duration = POLL_EVERY;
const RETRY_AFTER: Duration = POLL_EVERY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckResult<'a> {
    UpToDate,
    Available(&'a str),
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOrigin {
    Scheduled,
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
    started: bool,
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
            started: false,
        }
    }

    pub fn due(&self, allowed: bool, now: SystemTime) -> bool {
        let waiting = self.retry_at.is_some_and(|at| now < at);
        let gap = if self.started {
            CHECK_EVERY
        } else {
            STARTUP_GAP
        };
        let fresh = self
            .record
            .checked
            .map(|checked| UNIX_EPOCH + Duration::from_secs(checked))
            .and_then(|checked| now.duration_since(checked).ok())
            .is_some_and(|age| age < gap);
        allowed && !self.running && !waiting && !fresh
    }

    pub fn begin(&mut self) {
        self.running = true;
        self.started = true;
    }

    pub fn finished(
        &mut self,
        allowed: bool,
        now: SystemTime,
        result: CheckResult,
        origin: CheckOrigin,
    ) -> bool {
        if origin == CheckOrigin::Scheduled {
            self.running = false;
        }
        if !allowed {
            return false;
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

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn at(offset: Duration) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000) + offset
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pith-updates-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn checked_at(time: SystemTime) -> UpdateWatch {
        let mut watch = UpdateWatch::open(None);
        watch.finished(true, time, CheckResult::UpToDate, CheckOrigin::Manual);
        watch
    }

    fn running_after(time: SystemTime) -> UpdateWatch {
        let mut watch = checked_at(time);
        watch.begin();
        watch.finished(true, time, CheckResult::UpToDate, CheckOrigin::Scheduled);
        watch
    }

    #[test]
    fn opting_out_blocks_every_check() {
        let fresh = UpdateWatch::open(None);
        assert!(!fresh.due(false, at(Duration::ZERO)));
        let stale = checked_at(at(Duration::ZERO));
        assert!(!stale.due(false, at(10 * DAY)));
        assert!(stale.due(true, at(10 * DAY)));
    }

    #[test]
    fn a_fresh_install_checks_at_startup() {
        assert!(UpdateWatch::open(None).due(true, at(Duration::ZERO)));
    }

    #[test]
    fn startup_skips_a_check_made_within_the_last_hour() {
        let watch = checked_at(at(Duration::ZERO));
        assert!(!watch.due(true, at(HOUR / 2)));
        assert!(watch.due(true, at(2 * HOUR)));
    }

    #[test]
    fn after_the_first_check_the_next_one_is_due_a_day_later() {
        let watch = running_after(at(Duration::ZERO));
        assert!(!watch.due(true, at(DAY - Duration::from_secs(1))));
        assert!(watch.due(true, at(DAY)));
    }

    #[test]
    fn a_running_check_blocks_another_until_a_scheduled_one_finishes() {
        let mut watch = UpdateWatch::open(None);
        watch.begin();
        assert!(!watch.due(true, at(10 * DAY)));
        watch.finished(
            true,
            at(Duration::ZERO),
            CheckResult::UpToDate,
            CheckOrigin::Manual,
        );
        assert!(!watch.due(true, at(10 * DAY)));
        watch.finished(
            true,
            at(Duration::ZERO),
            CheckResult::UpToDate,
            CheckOrigin::Scheduled,
        );
        assert!(watch.due(true, at(10 * DAY)));
    }

    #[test]
    fn a_failed_check_retries_after_an_hour_and_keeps_the_last_success() {
        let mut watch = running_after(at(Duration::ZERO));
        watch.begin();
        watch.finished(
            true,
            at(2 * DAY),
            CheckResult::Failed,
            CheckOrigin::Scheduled,
        );
        assert!(!watch.due(true, at(2 * DAY + HOUR - Duration::from_secs(1))));
        assert!(watch.due(true, at(2 * DAY + HOUR)));
    }

    #[test]
    fn a_last_check_in_the_future_does_not_block_checking() {
        let watch = running_after(at(5 * DAY));
        assert!(watch.due(true, at(Duration::ZERO)));
    }

    #[test]
    fn a_manual_check_with_the_switch_off_records_and_announces_nothing() {
        let dir = scratch("opted-out");
        let mut watch = UpdateWatch::open(Some(&dir));
        let now = at(Duration::ZERO);
        assert!(!watch.finished(
            false,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Manual
        ));
        assert!(!dir.join(FILE).exists());
        assert!(watch.due(true, now));
        assert!(watch.finished(
            true,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Manual
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_version_is_announced_once_and_a_newer_one_again() {
        let mut watch = UpdateWatch::open(None);
        let now = at(Duration::ZERO);
        assert!(watch.finished(
            true,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Scheduled
        ));
        assert!(!watch.finished(
            true,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Scheduled
        ));
        assert!(!watch.finished(true, now, CheckResult::UpToDate, CheckOrigin::Scheduled));
        assert!(watch.finished(
            true,
            now,
            CheckResult::Available("0.3.1"),
            CheckOrigin::Scheduled
        ));
    }

    #[test]
    fn the_record_survives_a_restart_and_a_damaged_file_is_ignored() {
        let dir = scratch("record");
        let mut watch = UpdateWatch::open(Some(&dir));
        let now = at(Duration::ZERO);
        watch.finished(
            true,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Scheduled,
        );
        let mut reopened = UpdateWatch::open(Some(&dir));
        assert!(!reopened.due(true, now));
        assert!(!reopened.finished(
            true,
            now,
            CheckResult::Available("0.3.0"),
            CheckOrigin::Scheduled
        ));
        std::fs::write(dir.join(FILE), "checked = [not toml").unwrap();
        assert!(UpdateWatch::open(Some(&dir)).due(true, now));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
