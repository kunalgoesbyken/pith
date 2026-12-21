use std::path::Path;
use std::time::Duration;

use pith_core::{Counts, Day, Ledger, log};

use super::App;
use crate::host::clock::local_time;
use crate::settings::StatsView;

const STATS_FILE: &str = "stats.toml";
const STATS_FLUSH: Duration = Duration::from_secs(60);

fn today() -> Day {
    let now = local_time();
    Day::from_ymd(now.wYear, now.wMonth as u8, now.wDay as u8)
}

fn log_unsaved(result: Result<(), String>) {
    if let Err(error) = result {
        log(&format!("stats not saved: {error}"));
    }
}

pub struct Records {
    ledger: Ledger,
}

impl Records {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let mut ledger = Ledger::new(data_dir.map(|dir| dir.join(STATS_FILE)));
        if let Err(error) = ledger.load() {
            log(&format!(
                "stats not loaded, not saving them this session: {error}"
            ));
        }
        Self { ledger }
    }

    pub fn total(&self) -> Counts {
        self.ledger.stats().total()
    }

    pub fn view(&self) -> StatsView {
        let stats = self.ledger.stats();
        let day = today();
        StatsView {
            today: stats.today(day),
            total: stats.total(),
            days: stats.recent_words(day),
        }
    }

    pub fn record(&mut self, counts: Counts) -> bool {
        self.ledger.record(counts, today())
    }

    pub fn flush_due(&mut self) {
        log_unsaved(self.ledger.flush_every(STATS_FLUSH));
    }

    pub fn flush(&mut self) {
        log_unsaved(self.ledger.flush());
    }

    pub fn reset(&mut self) {
        log_unsaved(self.ledger.reset());
    }
}

impl App {
    pub(super) fn collect_stats(&mut self) {
        let counts = self.engine.take_counts();
        self.presenter.record_stats(counts, &self.prefs);
    }

    pub(super) fn reset_stats(&mut self) {
        self.engine.take_counts();
        self.presenter.reset_stats(&self.prefs);
    }
}
