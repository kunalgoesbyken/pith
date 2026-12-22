use std::path::Path;
use std::sync::Arc;

use pith_core::{AppCatalog, Config, Event, PlainVault, Sample, StyleStore, log};

use super::App;

const STYLE_FILE: &str = "style.toml";

pub(super) fn open(
    data_dir: Option<&Path>,
    config: &Config,
    apps: &'static AppCatalog,
) -> Option<StyleStore> {
    let mut store = StyleStore::open(data_dir?.join(STYLE_FILE), Box::new(PlainVault), apps)
        .inspect_err(|error| log(&format!("style not loaded, not learning: {error}")))
        .ok()?;
    if let Err(error) = store.forget_excluded(config) {
        log(&format!("style not saved: {error}"));
    }
    Some(store)
}

impl App {
    pub(super) fn learn(&mut self, sample: Sample) {
        let Some(store) = &mut self.style else { return };
        if let Err(error) = store.learn(sample) {
            log(&format!("style not saved: {error}"));
        }
        self.share_style();
    }

    pub(super) fn forget_excluded_style(&mut self) {
        let Some(store) = &mut self.style else { return };
        match store.forget_excluded(self.prefs.saved()) {
            Ok(true) => self.share_style(),
            Ok(false) => {}
            Err(error) => log(&format!("style not saved: {error}")),
        }
    }

    pub(super) fn share_style(&mut self) {
        let Some(store) = &self.style else { return };
        let memory = Arc::new(store.memory().clone());
        self.dispatch(Event::Style(memory));
    }
}
