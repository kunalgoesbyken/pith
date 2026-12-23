use std::path::PathBuf;

use pith_core::SourceKind;
use windows::Win32::Foundation::HWND;
use windows::core::{PCWSTR, w};

use super::App;
use crate::host::wide::wide;
use crate::ui::confirm_warning;

const CHOSEN_FOLDER_NOTE: &str = " The models in the Models folder you chose stay where they are: delete that folder yourself if you want them gone.";

pub(super) enum Confirm {
    DeleteData(PathBuf, bool),
    ForgetAbout,
    ForgetMemory,
    ForgetResults(Vec<String>),
    ForgetSource(SourceKind),
    ForgetStyle,
}

impl Confirm {
    pub(super) fn ask(&self, owner: Option<HWND>) -> bool {
        let (title, text) = match self {
            Confirm::DeleteData(_, chosen_folder) => (
                w!("Delete model and data"),
                format!(
                    "Delete the downloaded model and the local data of Pith from this PC, then close Pith? Your settings are kept. The model downloads again the next time Pith starts.{}",
                    if *chosen_folder { CHOSEN_FOLDER_NOTE } else { "" }
                ),
            ),
            Confirm::ForgetAbout => (
                w!("Forget what Pith knows about me"),
                "Forget every fact in About you? This cannot be undone.".to_string(),
            ),
            Confirm::ForgetMemory => (
                w!("Forget my memory"),
                "Forget everything Pith remembers from your writing and your windows? This cannot be undone.".to_string(),
            ),
            Confirm::ForgetResults(texts) => (
                w!("Forget search results"),
                format!(
                    "Forget the {} items that match this search? This cannot be undone.",
                    texts.len()
                ),
            ),
            Confirm::ForgetSource(kind) => (
                w!("Forget connected source"),
                format!(
                    "Turn off {} and erase what Pith read from it, including a saved link or address? This cannot be undone.",
                    kind.label()
                ),
            ),
            Confirm::ForgetStyle => (
                w!("Forget my style"),
                "Forget every sentence Pith learned from you? This cannot be undone.".to_string(),
            ),
        };
        let text = wide(&text);
        confirm_warning(owner, title, PCWSTR(text.as_ptr()))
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
            Confirm::DeleteData(dir, _) => {
                self.erasing = Some(dir);
                return true;
            }
            Confirm::ForgetAbout => self.forget_all_about(),
            Confirm::ForgetMemory => self.forget_all_memory(),
            Confirm::ForgetResults(texts) => self.forget_memories(texts),
            Confirm::ForgetSource(kind) => self.forget_source(kind),
            Confirm::ForgetStyle => self.forget_all_style(),
        }
        false
    }
}
