use crate::{Model, Preferences, SkipReason, TrayView};

pub struct Standing {
    model: Model,
    skip: Option<SkipReason>,
    notice: Option<String>,
    app: Option<String>,
}

impl Standing {
    pub fn new(notice: Option<String>) -> Self {
        Self {
            model: Model::Loading,
            skip: None,
            notice,
            app: None,
        }
    }

    pub fn set_model(&mut self, model: Model) {
        self.model = model;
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
            active: prefs.enabled(),
            pause: prefs.shown_pause(),
            foreground: self.app().map(|name| prefs.foreground_app(name)),
        }
    }
}
