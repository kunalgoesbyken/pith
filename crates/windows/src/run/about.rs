use std::path::Path;
use std::sync::Arc;

use pith_core::{Event, Profile, ProfileStore, SignOff, Tidied, log};

use super::App;
use super::store_slot::StoreSlot;
use crate::host::vault::DpapiVault;
use crate::settings::AboutView;

const ABOUT_FILE: &str = "about.bin";
const FULL: &str = "About you is full. Remove a line, then try again.";
const TOO_LONG: &str = "A line in About you is too long, so nothing was saved.";
const NOT_SAVED: &str = "About you could not be saved.";
const NOTICED: &str = "Pith noticed how you end your messages. Keep it in Settings, About you.";

pub struct About {
    store: StoreSlot<ProfileStore>,
    noticed: Vec<String>,
}

fn open_store(path: &Path) -> Result<ProfileStore, String> {
    ProfileStore::open(path.to_path_buf(), Box::new(DpapiVault))
}

impl About {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let store = StoreSlot::open(
            data_dir.map(|dir| dir.join(ABOUT_FILE)),
            "about you",
            open_store,
        );
        Self {
            store,
            noticed: Vec::new(),
        }
    }

    pub fn expire_copies(&self) {
        self.store.expire_copies();
    }

    fn lines(&self) -> Vec<String> {
        self.store
            .as_ref()
            .map(|store| store.profile().lines().to_vec())
            .unwrap_or_default()
    }

    pub fn profile(&self) -> Arc<Profile> {
        Arc::new(Profile::new(self.lines()))
    }

    pub fn view(&self) -> AboutView {
        AboutView {
            lines: self.lines(),
            noticed: self.noticed.clone(),
        }
    }

    fn save(&mut self, text: &str) -> Result<(), &'static str> {
        let tidied = Tidied::typed(text);
        if tidied.over_limit > 0 {
            return Err(FULL);
        }
        if tidied.overlong > 0 {
            return Err(TOO_LONG);
        }
        let store = self.store.as_mut().ok_or(NOT_SAVED)?;
        store.save(Profile::new(tidied.lines)).map_err(|error| {
            log(&format!("about you not saved: {error}"));
            NOT_SAVED
        })
    }

    fn erase(&mut self) -> Result<(), &'static str> {
        self.noticed.clear();
        self.store.erase(ProfileStore::erase).map_err(|error| {
            log(&format!("about you not erased: {error}"));
            "About you could not be fully erased."
        })
    }
}

impl App {
    pub(super) fn save_about(&mut self, text: &str) -> bool {
        let saved = self.about.save(text);
        if let Err(message) = saved {
            self.presenter.notify(message);
        }
        self.about_changed();
        saved.is_ok()
    }

    pub(super) fn add_about(&mut self, added: Vec<String>) -> bool {
        let mut lines = self.about.lines();
        lines.extend(added);
        self.save_about(&lines.join("\n"))
    }

    pub(super) fn keep_noticed(&mut self, line: String) {
        if self.add_about(vec![line.clone()]) {
            self.about.noticed.retain(|noticed| *noticed != line);
            self.about_changed();
        }
    }

    pub(super) fn drop_noticed(&mut self, line: &str) {
        self.about.noticed.retain(|noticed| noticed != line);
        self.about_changed();
    }

    pub(super) fn forget_all_about(&mut self) {
        if let Err(message) = self.about.erase() {
            self.presenter.notify(message);
        }
        self.about_changed();
    }

    pub(super) fn note_sign_off(&mut self, sign_off: SignOff) {
        let line = sign_off.line();
        if !self.about.noticed.contains(&line) {
            self.about.noticed.push(line);
            self.presenter.notify(NOTICED);
            self.about_changed();
        }
    }

    pub(super) fn reopen_about(&mut self) {
        if self.about.store.reopen(open_store) {
            self.about_changed();
        }
    }

    pub(super) fn about_changed(&mut self) {
        self.presenter.set_about(self.about.view());
        self.dispatch(Event::About(self.about.profile()));
    }
}
