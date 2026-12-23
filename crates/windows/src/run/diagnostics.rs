use std::path::PathBuf;

use pith_core::{Diagnostics, Report, current_log, log};

use super::App;
use crate::host::open::open_target;
use crate::host::os;
use crate::input::clipboard::copy;

const HOME_VARIABLE: &str = "USERPROFILE";

impl App {
    pub(super) fn report_problem(&self) {
        let standing = &self.presenter.standing;
        let Some(app) = standing.app() else { return };
        let why = standing.why(&self.prefs);
        let name = self.prefs.foreground_app(app).name;
        let url = Report {
            os: os::edition(),
            os_build: &os::name(),
            app: &name,
            reason: &why.reason,
        }
        .url();
        log("opened the bug report page");
        open_target(&url);
    }

    pub(super) fn copy_diagnostics(&mut self) {
        let status = self.presenter.standing.status_summary(&self.prefs);
        let why = self.presenter.standing.why(&self.prefs);
        let private: Vec<PathBuf> = std::env::var_os(HOME_VARIABLE)
            .map(PathBuf::from)
            .into_iter()
            .chain(self.data_dir.clone())
            .chain(self.prefs.config_path().map(PathBuf::from))
            .collect();
        let report = Diagnostics {
            os: &os::name(),
            status: &status,
            why: Some(&why.reason),
            config: self.prefs.saved(),
            recommended: self.prefs.recommended(),
            log: current_log(),
            private: &private,
        }
        .report();
        if copy(&report) {
            self.presenter.notify("Diagnostics copied to the clipboard");
        } else {
            log("diagnostics not copied: the clipboard is busy");
            self.presenter
                .notify("Could not copy diagnostics, try again");
        }
    }
}
