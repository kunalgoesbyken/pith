use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::core::w;

use super::App;
use crate::ui::confirm_warning;

pub(super) enum Confirm {
    DeleteData(PathBuf),
    ForgetAbout,
    ForgetMemory,
    ForgetStyle,
}

impl Confirm {
    pub(super) fn ask(&self, owner: Option<HWND>) -> bool {
        let (title, text) = match self {
            Confirm::DeleteData(_) => (
                w!("Delete model and data"),
                w!(
                    "Delete the downloaded model and the local data of Pith from this PC, then close Pith? Your settings are kept. The model downloads again the next time Pith starts."
                ),
            ),
            Confirm::ForgetAbout => (
                w!("Forget what Pith knows about me"),
                w!("Forget every fact in About you? This cannot be undone."),
            ),
            Confirm::ForgetMemory => (
                w!("Forget my memory"),
                w!(
                    "Forget everything Pith remembers from your writing and your windows? This cannot be undone."
                ),
            ),
            Confirm::ForgetStyle => (
                w!("Forget my style"),
                w!("Forget every sentence Pith learned from you? This cannot be undone."),
            ),
        };
        confirm_warning(owner, title, text)
    }
}

impl App {
    pub(super) fn confirm(&mut self, what: Confirm) {
        self.confirming.push_back(what);
    }

    pub(super) fn next_confirmation(&mut self) -> Option<(Confirm, Option<HWND>)> {
        let what = self.confirming.pop_front()?;
        Some((what, self.presenter.settings_owner()))
    }

    pub(super) fn confirmed(&mut self, what: Confirm) -> bool {
        match what {
            Confirm::DeleteData(dir) => {
                self.erasing = Some(dir);
                return true;
            }
            Confirm::ForgetAbout => self.forget_all_about(),
            Confirm::ForgetMemory => self.forget_all_memory(),
            Confirm::ForgetStyle => self.forget_all_style(),
        }
        false
    }
}
