use crate::{DOWNLOADING_TITLE, Model, Preferences, SkipReason, TrayView};

pub struct Standing {
    model: Model,
    downloaded: bool,
    reported: Option<String>,
    skip: Option<SkipReason>,
    notice: Option<String>,
    app: Option<String>,
}

impl Standing {
    pub fn new(notice: Option<String>) -> Self {
        Self {
            model: Model::Loading,
            downloaded: false,
            reported: None,
            skip: None,
            notice,
            app: None,
        }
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

    pub fn set_skip(&mut self, skip: Option<SkipReason>) {
        self.skip = skip;
    }

    pub fn set_app(&mut self, app: &str) {
        if self.app.as_deref() != Some(app) {
            self.app = Some(app.to_string());
        }
    }

    pub fn app(&self) -> Option<&str> {
        self.app.as_deref()
    }

    pub fn status_line(&self, prefs: &Preferences) -> String {
        prefs.status_line(&self.model, self.skip, self.notice.as_deref())
    }

    pub fn status_summary(&self, prefs: &Preferences) -> String {
        prefs.status_summary(&self.model, self.skip, self.notice.as_deref())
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Transfer;

    #[test]
    fn a_finished_download_is_announced_once_and_a_plain_load_is_not() {
        let mut standing = Standing::new(None);
        assert!(!standing.set_model(Model::Loading));
        assert!(!standing.set_model(Model::Ready));
        assert!(!standing.set_model(Model::Downloading(Transfer::new(1, 2))));
        assert!(!standing.set_model(Model::Loading));
        assert!(standing.set_model(Model::Ready));
        assert!(!standing.set_model(Model::Ready));
    }

    #[test]
    fn a_failure_is_new_once_until_the_model_is_ready_or_reloaded() {
        let mut standing = Standing::new(None);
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
        let mut standing = Standing::new(None);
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
