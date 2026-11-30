use std::path::Path;
use std::sync::Arc;

use pith_core::{Event, Profile, ProfileStore, SignOff, log};

use super::App;
use crate::settings::AboutView;
use crate::system::vault::DpapiVault;

const ABOUT_FILE: &str = "about.bin";
const NOTICED: &str = "Pith noticed how you end your messages. Keep it in Settings, About you.";

pub struct About {
    store: Option<ProfileStore>,
    noticed: Vec<String>,
}

impl About {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let store = data_dir.and_then(|dir| {
            ProfileStore::open(dir.join(ABOUT_FILE), Box::new(DpapiVault))
                .inspect_err(|error| log(&format!("about you not loaded: {error}")))
                .ok()
        });
        Self {
            store,
            noticed: Vec::new(),
        }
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

    fn save(&mut self, text: &str) {
        let Some(store) = &mut self.store else { return };
        let (profile, _) = Profile::typed(text);
        if let Err(error) = store.save(profile) {
            log(&format!("about you not saved: {error}"));
        }
    }

    fn erase(&mut self) {
        let Some(store) = &mut self.store else { return };
        if let Err(error) = store.erase() {
            log(&format!("about you not erased: {error}"));
        }
        self.noticed.clear();
    }
}

impl App {
    pub(super) fn save_about(&mut self, text: &str) {
        self.about.save(text);
        self.about_changed();
    }

    pub(super) fn add_about(&mut self, added: Vec<String>) {
        let mut lines = self.about.lines();
        lines.extend(added);
        self.save_about(&lines.join("\n"));
    }

    pub(super) fn keep_noticed(&mut self, line: String) {
        self.about.noticed.retain(|noticed| *noticed != line);
        self.add_about(vec![line]);
    }

    pub(super) fn drop_noticed(&mut self, line: &str) {
        self.about.noticed.retain(|noticed| noticed != line);
        self.about_changed();
    }

    pub(super) fn forget_all_about(&mut self) {
        if self.presenter.confirm_forget_about() {
            self.about.erase();
            self.about_changed();
        }
    }

    pub(super) fn note_sign_off(&mut self, sign_off: SignOff) {
        let line = sign_off.line();
        if !self.about.noticed.contains(&line) {
            self.about.noticed.push(line);
            self.presenter.notify(NOTICED);
            self.about_changed();
        }
    }

    pub(super) fn about_changed(&mut self) {
        self.presenter.set_about(self.about.view());
        self.dispatch(Event::About(self.about.profile()));
    }
}
