use std::path::PathBuf;

use pith_core::{Diagnostics, current_log, log};

use super::App;
use crate::input::clipboard::copy;
use crate::system::os;

const HOME_VARIABLE: &str = "USERPROFILE";

impl App {
    pub(super) fn copy_diagnostics(&mut self) {
        let status = self.presenter.standing.status_summary(&self.prefs);
        let private: Vec<PathBuf> = std::env::var_os(HOME_VARIABLE)
            .map(PathBuf::from)
            .into_iter()
            .chain(self.data_dir.clone())
            .chain(self.prefs.config_path().map(PathBuf::from))
            .collect();
        let report = Diagnostics {
            os: &os::name(),
            status: &status,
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
