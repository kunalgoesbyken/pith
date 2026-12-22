use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::AppCatalog;

pub(super) struct IgnoreTracker {
    apps: &'static AppCatalog,
    counts: HashMap<String, u32>,
    paused: Vec<Paused>,
}

struct Paused {
    key: String,
    name: String,
    since: Instant,
}

#[cfg(test)]
impl Default for IgnoreTracker {
    fn default() -> Self {
        Self::new(&AppCatalog::EMPTY)
    }
}

impl IgnoreTracker {
    pub(super) fn new(apps: &'static AppCatalog) -> Self {
        Self {
            apps,
            counts: HashMap::new(),
            paused: Vec::new(),
        }
    }

    fn key(&self, app: &str) -> String {
        self.apps.id_of(app)
    }

    pub(super) fn ignored(&mut self, app: &str, limit: u32) -> bool {
        let key = self.key(app);
        if self.paused.iter().any(|paused| paused.key == key) {
            return false;
        }
        let count = self.counts.entry(key.clone()).or_default();
        *count = count.saturating_add(1);
        if limit == 0 || *count < limit {
            return false;
        }
        self.counts.remove(&key);
        self.paused.push(Paused {
            key,
            name: app.to_string(),
            since: Instant::now(),
        });
        true
    }

    pub(super) fn accepted(&mut self, app: &str) {
        self.counts.remove(&self.key(app));
    }

    pub(super) fn resume(&mut self, app: &str) -> bool {
        let key = self.key(app);
        self.counts.remove(&key);
        let before = self.paused.len();
        self.paused.retain(|paused| paused.key != key);
        self.paused.len() != before
    }

    pub(super) fn in_a_row(&self, app: &str) -> u32 {
        self.counts.get(&self.key(app)).copied().unwrap_or_default()
    }

    pub(super) fn is_paused(&self, app: &str) -> bool {
        let key = self.key(app);
        self.paused.iter().any(|paused| paused.key == key)
    }

    pub(super) fn paused(&self) -> Vec<String> {
        self.paused
            .iter()
            .map(|paused| paused.name.clone())
            .collect()
    }

    pub(super) fn lapse(&mut self, now: Instant, hold: Duration) -> bool {
        let before = self.paused.len();
        self.paused
            .retain(|paused| now.saturating_duration_since(paused.since) < hold);
        self.paused.len() != before
    }

    pub(super) fn release_all(&mut self) -> bool {
        self.counts.clear();
        let had = !self.paused.is_empty();
        self.paused.clear();
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ignore_times(tracker: &mut IgnoreTracker, app: &str, times: u32, limit: u32) -> bool {
        (0..times).fold(false, |paused, _| tracker.ignored(app, limit) || paused)
    }

    #[test]
    fn pauses_exactly_at_the_limit() {
        let mut tracker = IgnoreTracker::default();
        assert!(!ignore_times(&mut tracker, "slack", 11, 12));
        assert!(!tracker.is_paused("slack"));
        assert!(tracker.ignored("slack", 12));
        assert!(tracker.is_paused("slack"));
        assert_eq!(tracker.paused(), vec!["slack".to_string()]);
        assert!(!tracker.ignored("slack", 12));
        assert_eq!(tracker.paused().len(), 1);

        let mut tracker = IgnoreTracker::default();
        for _ in 0..5 {
            assert!(!ignore_times(&mut tracker, "slack", 11, 12));
            tracker.accepted("slack");
        }
        assert!(!tracker.is_paused("slack"));
        assert!(!ignore_times(&mut tracker, "slack", 11, 12));
        assert!(tracker.ignored("slack", 12));

        let mut tracker = IgnoreTracker::default();
        assert!(!ignore_times(&mut tracker, "slack", 1000, 0));
        assert!(!tracker.is_paused("slack"));

        let mut tracker = IgnoreTracker::default();
        assert!(tracker.ignored("slack", 1));
        assert!(tracker.ignored("\u{c9}diteur", 1));
        assert!(tracker.is_paused("\u{e9}diteur"));
    }

    #[test]
    fn apps_count_separately_and_ignore_case() {
        let mut tracker = IgnoreTracker::default();
        assert!(!ignore_times(&mut tracker, "Slack", 5, 6));
        assert!(!ignore_times(&mut tracker, "notepad", 5, 6));
        assert!(tracker.ignored("SLACK", 6));
        assert!(tracker.is_paused("slack"));
        assert!(!tracker.is_paused("notepad"));
        tracker.accepted("notepad");
        assert!(!ignore_times(&mut tracker, "notepad", 5, 6));
        assert_eq!(tracker.paused(), vec!["SLACK".to_string()]);
    }

    #[test]
    fn resume_clears_pause_and_counter() {
        let mut tracker = IgnoreTracker::default();
        assert!(ignore_times(&mut tracker, "slack", 3, 3));
        assert!(tracker.resume("Slack"));
        assert!(!tracker.is_paused("slack"));
        assert!(tracker.paused().is_empty());
        assert!(!tracker.resume("slack"));
        assert!(!ignore_times(&mut tracker, "slack", 2, 3));
        assert!(tracker.ignored("slack", 3));
    }
}
