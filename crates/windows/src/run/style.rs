use std::path::Path;
use std::sync::Arc;

use pith_core::{Event, Forgetting, Recipient, Sample, StyleMemory, StyleStore, log};

use super::App;
use super::store_slot::StoreSlot;
use crate::apps::APPS;
use crate::host::vault::DpapiVault;
use crate::settings::{PersonLine, StyleLine};

const STYLE_FILE: &str = "style.bin";

pub struct Style(StoreSlot<StyleStore>);

fn open_store(path: &Path) -> Result<StyleStore, String> {
    StyleStore::open(path.to_path_buf(), Box::new(DpapiVault), &APPS)
}

impl Style {
    pub fn open(data_dir: Option<&Path>) -> Self {
        Self(StoreSlot::open(
            data_dir.map(|dir| dir.join(STYLE_FILE)),
            "style",
            open_store,
        ))
    }

    pub fn expire_copies(&self) {
        self.0.expire_copies();
    }

    pub fn memory(&self) -> Arc<StyleMemory> {
        let memory = self.0.as_ref().map(|store| store.memory().clone());
        Arc::new(memory.unwrap_or_default())
    }

    pub fn lines(&self) -> Vec<StyleLine> {
        let entries = self.0.as_ref().map(|store| store.memory().entries());
        entries
            .unwrap_or_default()
            .iter()
            .rev()
            .map(|sample| StyleLine {
                app: sample.app.clone(),
                text: sample.sentence.as_str().to_string(),
            })
            .collect()
    }

    pub fn people(&self) -> Vec<PersonLine> {
        let people = self.0.as_ref().map(|store| store.memory().people());
        people
            .unwrap_or_default()
            .iter()
            .rev()
            .map(|person| PersonLine {
                key: person.recipient().key().to_string(),
                name: person.recipient().label(),
                count: person.samples().len(),
            })
            .collect()
    }

    fn edit<T: Default>(&mut self, change: impl FnOnce(&mut StyleStore) -> Result<T, String>) -> T {
        let Some(store) = self.0.as_mut() else {
            return T::default();
        };
        change(store).unwrap_or_else(|error| {
            log(&format!("style not saved: {error}"));
            T::default()
        })
    }
}

impl App {
    pub(super) fn learn(&mut self, sample: Sample) {
        self.style.edit(|store| store.learn(sample));
        self.style_changed();
    }

    pub(super) fn forget_sentence(&mut self, app: &str, text: &str) {
        self.style.edit(|store| store.forget(app, text));
        self.style_changed();
    }

    pub(super) fn forget_style_by(&mut self, scope: &Forgetting, now: u64) {
        if self.style.edit(|store| store.forget_by(scope, now)) {
            self.style_changed();
        }
    }

    pub(super) fn forget_person(&mut self, key: &str) {
        let Some(recipient) = Recipient::from_key(key) else {
            return;
        };
        self.style.edit(|store| store.forget_person(&recipient));
        self.style_changed();
    }

    pub(super) fn forget_excluded_style(&mut self) {
        if self
            .style
            .edit(|store| store.forget_excluded(self.prefs.saved()))
        {
            self.style_changed();
        }
    }

    pub(super) fn forget_all_style(&mut self) {
        if let Err(error) = self.style.0.erase(StyleStore::erase) {
            log(&format!("style not erased: {error}"));
        }
        self.style_changed();
    }

    pub(super) fn reopen_style(&mut self) {
        if self.style.0.reopen(open_store) {
            self.style_changed();
        }
    }

    pub(super) fn style_changed(&mut self) {
        self.presenter
            .set_style(self.style.lines(), self.style.people());
        self.dispatch(Event::Style(self.style.memory()));
    }
}
