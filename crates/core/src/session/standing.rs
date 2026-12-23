use std::time::{Duration, Instant};

use crate::{
    Attribution, DOWNLOADING_TITLE, ForgetChoice, Model, Preferences, Remembered, SkipReason,
    TrayView, Why,
};

pub const FORGET_WITHIN: Duration = Duration::from_secs(5 * 60);

struct Recollection {
    label: String,
    item: Remembered,
    at: Instant,
}

pub struct Standing {
    model: Model,
    downloaded: bool,
    reported: Option<String>,
    skip: Option<SkipReason>,
    kept: Option<SkipReason>,
    elevated: bool,
    unreadable: bool,
    app: Option<String>,
    recollection: Option<Recollection>,
    waiting: usize,
}

impl Default for Standing {
    fn default() -> Self {
        Self::new()
    }
}

impl Standing {
    pub fn new() -> Self {
        Self {
            model: Model::Loading,
            downloaded: false,
            reported: None,
            skip: None,
            kept: None,
            elevated: false,
            unreadable: false,
            app: None,
            recollection: None,
            waiting: 0,
        }
    }

    pub fn set_waiting(&mut self, count: usize) {
        self.waiting = count;
    }

    pub fn set_model(&mut self, model: Model) -> bool {
        match model {
            Model::Downloading(_) => self.downloaded = true,
            Model::Failed(_) => self.downloaded = false,
            Model::Ready => self.reported = None,
            Model::Loading => {}
        }
        let arrived = self.downloaded && model == Model::Ready;
        if arrived {
            self.downloaded = false;
        }
        self.model = model;
        arrived
    }

    pub fn reload(&mut self) {
        self.downloaded = false;
        self.reported = None;
        self.model = Model::Loading;
    }

    pub fn is_new_failure(&mut self, error: &str) -> bool {
        let fresh = self.reported.as_deref() != Some(error);
        if fresh {
            self.reported = Some(error.to_string());
        }
        fresh
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn can_retry(&self) -> bool {
        matches!(self.model, Model::Failed(_))
    }

    fn tooltip(&self) -> Option<String> {
        let Model::Downloading(transfer) = &self.model else {
            return None;
        };
        Some(format!(
            "Pith \u{b7} {DOWNLOADING_TITLE}: {}",
            transfer.describe()
        ))
    }

    pub fn set_skip(&mut self, skip: Option<SkipReason>, reading: bool) {
        self.skip = skip;
        let now = self.shown_skip();
        if now.is_some() || reading {
            self.kept = now;
        }
    }

    pub fn set_auto_paused(&mut self, apps: &[String]) {
        let still = self
            .app
            .as_deref()
            .is_some_and(|app| apps.iter().any(|paused| paused.eq_ignore_ascii_case(app)));
        if !still && self.kept == Some(SkipReason::AutoPaused) {
            self.kept = None;
        }
    }

    pub fn set_elevated(&mut self, elevated: bool) {
        self.elevated = elevated;
    }

    pub fn set_unreadable(&mut self, unreadable: bool) {
        self.unreadable = unreadable;
    }

    fn shown_skip(&self) -> Option<SkipReason> {
        self.skip
            .or_else(|| self.elevated.then_some(SkipReason::Elevated))
            .or_else(|| self.unreadable.then_some(SkipReason::Unreadable))
    }

    pub fn set_app(&mut self, app: &str) {
        if self.app.as_deref() != Some(app) {
            self.app = Some(app.to_string());
            self.kept = None;
        }
    }

    pub fn app(&self) -> Option<&str> {
        self.app.as_deref()
    }

    pub fn clear_recollection(&mut self) {
        self.recollection = None;
    }

    pub fn note_source(&mut self, source: Option<&Attribution>, now: Instant) {
        self.recollection
            .take_if(|held| now.saturating_duration_since(held.at) > FORGET_WITHIN);
        let Some(source) = source else { return };
        if let Some(item) = &source.item {
            self.recollection = Some(Recollection {
                label: source.label.clone(),
                item: item.clone(),
                at: now,
            });
        }
    }

    fn recent_recollection(&self, now: Instant) -> Option<&Recollection> {
        self.recollection
            .as_ref()
            .filter(|held| now.saturating_duration_since(held.at) <= FORGET_WITHIN)
    }

    pub fn forget_choice(&self, now: Instant) -> Option<ForgetChoice> {
        self.recent_recollection(now).map(|held| ForgetChoice {
            label: held.label.clone(),
            app: held.item.name.clone(),
        })
    }

    pub fn take_remembered(&mut self, now: Instant) -> Option<Remembered> {
        self.recent_recollection(now)?;
        self.recollection.take().map(|held| held.item)
    }

    pub fn status_line(&self, prefs: &Preferences) -> String {
        prefs.status_line(&self.model, self.shown_skip())
    }

    pub fn status_summary(&self, prefs: &Preferences) -> String {
        prefs.status_summary(&self.model, self.shown_skip())
    }

    pub fn why(&self, prefs: &Preferences) -> Why {
        let app = self.app().unwrap_or_default();
        prefs.why(&self.model, self.shown_skip().or(self.kept), app)
    }

    pub fn tray_view(&self, prefs: &Preferences) -> TrayView {
        TrayView {
            status: self.status_line(prefs),
            tooltip: self.tooltip(),
            can_retry: self.can_retry(),
            active: prefs.enabled(),
            pause: prefs.shown_pause(),
            foreground: self.app().map(|name| prefs.foreground_app(name)),
            memory: prefs.saved().uses_memory(),
            memory_pause: prefs.shown_memory_pause(),
            forget: self.forget_choice(Instant::now()),
            window: self.app().is_some(),
            why: Some(self.why(prefs)),
            waiting: self.waiting,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{Attribution, Remembered, Transfer};

    const MINUTE: Duration = Duration::from_secs(60);

    fn remembered(text: &str) -> Attribution {
        Attribution {
            label: "from Teams: Chat".into(),
            item: Some(Remembered {
                text: text.into(),
                app: "ms-teams".into(),
                name: "Teams".into(),
            }),
        }
    }

    fn recent() -> Attribution {
        Attribution {
            label: "from Chrome: Calendar".into(),
            item: None,
        }
    }

    #[test]
    fn a_remembered_source_can_be_forgotten_for_five_minutes_and_not_after() {
        let mut standing = Standing::new();
        let start = Instant::now();
        assert_eq!(standing.forget_choice(start), None);
        standing.note_source(Some(&remembered("Flight on Monday")), start);
        assert_eq!(
            standing.forget_choice(start + MINUTE),
            Some(ForgetChoice {
                label: "from Teams: Chat".into(),
                app: "Teams".into(),
            })
        );
        assert!(standing.forget_choice(start + FORGET_WITHIN).is_some());
        let late = start + FORGET_WITHIN + Duration::from_secs(1);
        assert_eq!(standing.forget_choice(late), None);
        assert_eq!(standing.take_remembered(late), None);
    }

    #[test]
    fn a_label_without_a_remembered_item_keeps_the_last_remembered_one() {
        let mut standing = Standing::new();
        let start = Instant::now();
        standing.note_source(Some(&remembered("Flight on Monday")), start);
        standing.note_source(Some(&recent()), start + MINUTE);
        standing.note_source(None, start + MINUTE);
        let kept = standing.forget_choice(start + 2 * MINUTE).unwrap();
        assert_eq!(kept.label, "from Teams: Chat");
        standing.note_source(Some(&remembered("Dinner on Friday")), start + 2 * MINUTE);
        let taken = standing.take_remembered(start + 3 * MINUTE).unwrap();
        assert_eq!(taken.text, "Dinner on Friday");
        assert_eq!(taken.app, "ms-teams");
    }

    #[test]
    fn forgetting_takes_the_choice_away_so_a_second_click_does_nothing() {
        let mut standing = Standing::new();
        let start = Instant::now();
        standing.note_source(Some(&remembered("Flight on Monday")), start);
        assert!(standing.take_remembered(start).is_some());
        assert_eq!(standing.take_remembered(start), None);
        assert_eq!(standing.forget_choice(start), None);
    }

    #[test]
    fn a_finished_download_is_announced_once_and_a_plain_load_is_not() {
        let mut standing = Standing::new();
        assert!(!standing.set_model(Model::Loading));
        assert!(!standing.set_model(Model::Ready));
        assert!(!standing.set_model(Model::Downloading(Transfer::new(1, 2))));
        assert!(!standing.set_model(Model::Loading));
        assert!(standing.set_model(Model::Ready));
        assert!(!standing.set_model(Model::Ready));
    }

    #[test]
    fn a_failure_is_new_once_until_the_model_is_ready_or_reloaded() {
        let mut standing = Standing::new();
        assert!(standing.is_new_failure("offline"));
        assert!(!standing.is_new_failure("offline"));
        assert!(standing.is_new_failure("disk full"));
        standing.set_model(Model::Ready);
        assert!(standing.is_new_failure("disk full"));
        standing.reload();
        assert!(standing.is_new_failure("disk full"));
    }

    #[test]
    fn a_failed_download_can_be_retried_and_shows_progress_in_the_tooltip() {
        let mut standing = Standing::new();
        standing.set_model(Model::Downloading(Transfer {
            done: 120_000_000,
            total: 271_000_000,
            bytes_per_second: Some(3_800_000),
        }));
        assert_eq!(
            standing.tooltip().as_deref(),
            Some("Pith \u{b7} Downloading the model: 120 of 271 MB, about 40 s left")
        );
        assert!(!standing.can_retry());
        standing.set_model(Model::Failed("offline".into()));
        assert!(standing.can_retry() && standing.tooltip().is_none());
        assert!(!standing.set_model(Model::Ready));
    }
}
