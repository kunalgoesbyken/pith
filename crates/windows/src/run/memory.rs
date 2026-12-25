use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pith_core::{
    Embed, Event, Forgetting, Memory, MemoryItem, MemoryStore, Note, Setting, Sources, Transfer,
    age_text, export_json, log, read_export, window_key,
};
use pith_infer::{EMBEDDER_FOLDER, StaticEmbedder, download_embedder};

use super::fetch::Fetch;
use super::store_slot::StoreSlot;
use super::{App, Inbound};
use crate::host::clock::local_time;
use crate::host::vault::DpapiVault;
use crate::settings::{ForgetSpan, MeaningView, MemoryLine, MemoryView};

const MEMORY_FILE: &str = "memory.bin";
const HOUR: Duration = Duration::from_secs(60 * 60);
const SAVE_EVERY: Duration = Duration::from_secs(120);
const AGES_EVERY: Duration = Duration::from_secs(30);
const NOT_SAVED: &str = "Memory could not be saved.";
const NOT_EXPORTED: &str = "Memory could not be exported.";
const NOT_IMPORTED: &str = "Memory could not be imported.";
const OWN_FILE: &str = "Choose another file: that is Pith's own memory file.";
const EXPORTED: &str = "Memory exported. The file is plain text, not encrypted.";

pub enum Meaning {
    Downloading(Transfer),
    Loading,
    Ready(Arc<dyn Embed>),
    Failed(String),
}

pub struct Memories {
    store: StoreSlot<MemoryStore>,
    memory: Arc<Memory>,
    meaning: Option<Meaning>,
    fetch: Fetch,
    saved_at: Instant,
    viewed_at: Instant,
}

fn open_store(path: &Path) -> Result<MemoryStore, String> {
    MemoryStore::open(path.to_path_buf(), Box::new(DpapiVault), now_secs())
}

fn now_secs() -> u64 {
    crate::sources::now().unsigned_abs()
}

impl Memories {
    pub fn expire_copies(&self) {
        self.store.expire_copies();
    }

    pub fn open(data_dir: Option<&Path>) -> Self {
        let store = StoreSlot::open(
            data_dir.map(|dir| dir.join(MEMORY_FILE)),
            "memory",
            open_store,
        );
        let memory = Memory::default().sync(
            &store
                .as_ref()
                .map_or_else(Vec::new, |store| store.fresh(now_secs())),
        );
        Self {
            store,
            memory: Arc::new(memory),
            meaning: None,
            fetch: Fetch::default(),
            saved_at: Instant::now(),
            viewed_at: Instant::now(),
        }
    }

    pub fn release(&mut self) {
        self.fetch.cancel();
        self.meaning = None;
    }

    pub fn finish_by(&mut self, deadline: Instant) {
        self.fetch.finish_by(deadline);
    }

    pub(super) fn items(&self) -> Vec<MemoryItem> {
        self.store
            .as_ref()
            .map_or_else(Vec::new, |store| store.fresh(now_secs()))
    }

    fn embedder(&self) -> Option<Arc<dyn Embed>> {
        match &self.meaning {
            Some(Meaning::Ready(embedder)) => Some(Arc::clone(embedder)),
            _ => None,
        }
    }

    fn resync(&mut self) {
        self.memory = Arc::new(self.memory.sync(&self.items()));
    }

    pub fn edit(
        &mut self,
        change: impl FnOnce(&mut MemoryStore) -> Result<bool, String>,
    ) -> Option<String> {
        let failure = self.store.as_mut().and_then(|store| change(store).err());
        self.resync();
        failure
    }

    pub fn set_sources(&mut self, sources: Arc<Sources>) {
        self.memory = Arc::new(self.memory.with_sources(sources));
    }

    fn rebuild(&mut self) {
        let sources = self.memory.sources();
        self.memory = Arc::new(Memory::new(self.embedder()).with_sources(sources));
        self.resync();
    }

    pub fn view(&self) -> MemoryView {
        let now = now_secs();
        let lines = self
            .items()
            .iter()
            .rev()
            .map(|item| MemoryLine {
                kind: item.kind,
                text: item.text.clone(),
                app: item.app.clone(),
                title: item.title.clone(),
                when: age_text(now, item.at),
            })
            .collect();
        let meaning = match &self.meaning {
            None => MeaningView::Off,
            Some(Meaning::Downloading(transfer)) => MeaningView::Downloading(*transfer),
            Some(Meaning::Loading) => MeaningView::Loading,
            Some(Meaning::Ready(_)) => MeaningView::Ready,
            Some(Meaning::Failed(reason)) => MeaningView::Failed(reason.clone()),
        };
        MemoryView {
            lines: Arc::new(lines),
            meaning,
        }
    }

    fn expire(&mut self) -> bool {
        let Some(store) = self.store.as_mut() else {
            return false;
        };
        store.expire(now_secs()).unwrap_or_else(|error| {
            log(&format!("memory not saved: {error}"));
            false
        })
    }

    pub fn flush(&mut self, force: bool) {
        if !force && self.saved_at.elapsed() < SAVE_EVERY {
            return;
        }
        self.saved_at = Instant::now();
        if let Some(Err(error)) = self.store.as_mut().map(MemoryStore::flush) {
            log(&format!("memory not saved: {error}"));
        }
    }
}

pub enum MeaningEvent {
    Downloading(Transfer),
    Loading,
    Ready(Arc<dyn Embed>),
    Failed(String),
}

impl App {
    pub(super) fn remember(&mut self, notes: Vec<Note>) {
        let changed = self
            .memories
            .store
            .as_mut()
            .is_some_and(|store| store.add(notes, now_secs()));
        if changed {
            self.memory_changed();
        }
    }

    pub(super) fn forget_memory(&mut self, text: &str) {
        self.forget_by(Forgetting::Text(vec![text.to_string()]));
    }

    pub(super) fn forget_memories(&mut self, texts: Vec<String>) {
        self.forget_by(Forgetting::Text(texts));
    }

    pub(super) fn forget_window(&mut self, app: &str, title: &str) {
        self.forget_by(Forgetting::Window {
            app: app.to_string(),
            title: title.to_string(),
        });
    }

    pub(super) fn forget_last(&mut self, span: ForgetSpan) {
        let since = match span {
            ForgetSpan::Hour => HOUR,
            ForgetSpan::Today => {
                let now = local_time();
                Duration::from_secs(
                    u64::from(now.wHour) * 3600
                        + u64::from(now.wMinute) * 60
                        + u64::from(now.wSecond),
                )
            }
        };
        self.forget_by(Forgetting::Last(since));
    }

    pub(super) fn keep_nothing_from_window(&mut self) {
        let title = self
            .presenter
            .foreground_title()
            .filter(|title| !title.trim().is_empty());
        let app = self.presenter.standing.app().map(str::to_string);
        let (Some(title), Some(app)) = (title, app) else {
            self.presenter
                .notify("Pith could not find the window to keep out.");
            return;
        };
        self.change(Setting::HideTitle(title.clone()));
        if !self.prefs.saved().hides_title(&title) {
            return;
        }
        self.forget_window(&app, &window_key(&title));
        self.presenter
            .notify("Pith keeps nothing from this window now. Suggestions still work. Manage it in Settings, Apps.");
    }

    fn forget_by(&mut self, scope: Forgetting) {
        self.presenter.standing.clear_recollection();
        self.dispatch(Event::Forget(scope.clone()));
        let apps = self.prefs.saved().apps;
        self.edit_memory(|store| store.forget_by(&scope, apps, now_secs()));
        self.forget_style_by(&scope, now_secs());
    }

    pub(super) fn forget_last_item(&mut self) {
        if let Some(item) = self.presenter.standing.take_remembered(Instant::now()) {
            self.forget_memory(&item.text);
        }
    }

    pub(super) fn forget_last_app(&mut self) {
        if let Some(item) = self.presenter.standing.take_remembered(Instant::now()) {
            self.change(Setting::MemorySkip(item.app));
        }
    }

    pub(super) fn forget_excluded_memory(&mut self) {
        let config = self.prefs.saved().clone();
        if !config.uses_memory() {
            self.presenter.standing.clear_recollection();
        }
        self.edit_memory(|store| store.forget_excluded(&config));
    }

    pub(super) fn export_memory(&mut self, path: &Path) {
        if self
            .memories
            .store
            .as_ref()
            .is_some_and(|store| store.owns(path))
        {
            self.presenter.notify(OWN_FILE);
            return;
        }
        let written = export_json(&self.memories.items())
            .and_then(|json| std::fs::write(path, json).map_err(|error| error.to_string()));
        match written {
            Ok(()) => self.presenter.notify(EXPORTED),
            Err(error) => {
                log(&format!("memory not exported: {error}"));
                self.presenter.notify(NOT_EXPORTED);
            }
        }
    }

    pub(super) fn import_memory(&mut self, path: &Path) {
        if self
            .memories
            .store
            .as_ref()
            .is_some_and(|store| store.owns(path))
        {
            self.presenter.notify(OWN_FILE);
            return;
        }
        let items = match read_export(path) {
            Ok(items) => items,
            Err(error) => {
                self.presenter.notify(&error);
                return;
            }
        };
        let config = self.prefs.saved().clone();
        let imported = self
            .memories
            .store
            .as_mut()
            .map(|store| store.import(items, &config, now_secs()));
        match imported {
            Some(Ok(imported)) => {
                self.memory_changed();
                self.presenter.notify(&imported.notice());
            }
            Some(Err(error)) => {
                log(&format!("memory not imported: {error}"));
                self.presenter.notify(NOT_IMPORTED);
            }
            None => self.presenter.notify(NOT_IMPORTED),
        }
    }

    pub(super) fn forget_all_memory(&mut self) {
        self.presenter.standing.clear_recollection();
        if let Err(error) = self.memories.store.erase(MemoryStore::erase) {
            log(&format!("memory not erased: {error}"));
            self.presenter.notify("Memory could not be fully erased.");
        }
        self.memory_changed();
    }

    fn edit_memory(&mut self, change: impl FnOnce(&mut MemoryStore) -> Result<bool, String>) {
        if let Some(error) = self.memories.edit(change) {
            log(&format!("memory not saved: {error}"));
            self.presenter.notify(NOT_SAVED);
        }
        self.publish_memory();
    }

    pub(super) fn reopen_memory(&mut self) {
        if self.memories.store.reopen(open_store) {
            self.forget_excluded_memory();
            self.memory_changed();
        }
    }

    pub(super) fn memory_changed(&mut self) {
        self.memories.resync();
        self.publish_memory();
    }

    fn publish_memory(&mut self) {
        self.memories.viewed_at = Instant::now();
        self.presenter.set_memory(self.memories.view());
        self.publish_waiting();
        self.dispatch(Event::Memory(Arc::clone(&self.memories.memory)));
    }

    pub(super) fn refresh_memory_ages(&mut self) {
        if self.memories.viewed_at.elapsed() < AGES_EVERY {
            return;
        }
        if self.memories.expire() {
            self.memory_changed();
        } else {
            self.memories.viewed_at = Instant::now();
            self.presenter.set_memory(self.memories.view());
            self.publish_waiting();
        }
    }

    pub(super) fn save_memory(&mut self, force: bool) {
        self.memories.flush(force);
    }

    pub(super) fn sync_meaning(&mut self) {
        let wanted = self.prefs.saved().uses_meaning();
        match (wanted, &self.memories.meaning) {
            (true, None) => self.start_meaning(),
            (false, Some(_)) => self.stop_meaning(),
            _ => {}
        }
    }

    pub(super) fn retry_meaning(&mut self) {
        if matches!(self.memories.meaning, Some(Meaning::Failed(_))) {
            self.start_meaning();
        }
    }

    fn start_meaning(&mut self) {
        let Some(dir) = self.data_dir.as_ref().map(|dir| dir.join(EMBEDDER_FOLDER)) else {
            return;
        };
        self.memories.meaning = Some(Meaning::Downloading(Transfer::default()));
        let inbox = self.inbox.clone();
        self.memories.fetch.start(move |epoch, cancel| {
            let post = |event| inbox.post(Inbound::Meaning(epoch, event));
            let fetched = download_embedder(&dir, &|| cancel.load(Ordering::SeqCst), &|transfer| {
                post(MeaningEvent::Downloading(transfer))
            });
            let loaded = fetched.map_err(|failure| failure.message).and_then(|()| {
                post(MeaningEvent::Loading);
                StaticEmbedder::load(&dir)
            });
            post(match loaded {
                Ok(embedder) => MeaningEvent::Ready(Arc::new(embedder)),
                Err(reason) => MeaningEvent::Failed(reason),
            });
        });
        self.meaning_changed();
    }

    fn stop_meaning(&mut self) {
        self.memories.fetch.cancel();
        self.memories.meaning = None;
        self.memories.rebuild();
        self.memory_changed();
    }

    pub(super) fn meaning_event(&mut self, epoch: u64, event: MeaningEvent) {
        if epoch != self.memories.fetch.epoch() || self.memories.meaning.is_none() {
            return;
        }
        let ready = matches!(event, MeaningEvent::Ready(_));
        if let MeaningEvent::Failed(reason) = &event {
            log(&format!("meaning search not ready: {reason}"));
        }
        self.memories.meaning = Some(match event {
            MeaningEvent::Downloading(transfer) => Meaning::Downloading(transfer),
            MeaningEvent::Loading => Meaning::Loading,
            MeaningEvent::Ready(embedder) => Meaning::Ready(embedder),
            MeaningEvent::Failed(reason) => Meaning::Failed(reason),
        });
        if ready {
            self.memories.rebuild();
            self.memory_changed();
        } else {
            self.meaning_changed();
        }
    }

    fn meaning_changed(&mut self) {
        self.presenter.set_memory(self.memories.view());
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pith_core::{MemoryKind, MemoryStore};

    fn note(text: &str) -> Note {
        Note {
            kind: MemoryKind::Wrote,
            text: text.into(),
            app: "outlook".into(),
            title: String::new(),
            full_title: String::new(),
        }
    }

    #[test]
    fn a_delete_that_cannot_be_saved_still_stops_the_text_being_used() {
        let dir = std::env::temp_dir().join(format!("pith-memories-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut memories = Memories::open(Some(&dir));
        let text = "I will send the revised budget to Priya on Friday.";
        let store: &mut MemoryStore = memories.store.as_mut().unwrap();
        store.add(vec![note(text)], now_secs());
        memories.resync();
        assert_eq!(memories.memory.len(), 1);
        std::fs::create_dir_all(dir.join("memory.bin.tmp")).unwrap();
        let failure = memories.edit(|store| store.forget(text, now_secs()));
        assert!(failure.is_some());
        assert_eq!(memories.memory.len(), 0);
        assert!(memories.store.as_ref().unwrap().items().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
