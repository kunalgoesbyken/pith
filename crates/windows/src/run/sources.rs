use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pith_core::{Link, Setting, SourceKind, SourceStore, Sources, age_text, log, parse_link};

use super::{App, Inbound};
use crate::settings::{SourceLine, SourcesView};
use crate::sources::{self as fetch, Pull};
use crate::system::vault::DpapiVault;

const SOURCES_FILE: &str = "sources.bin";
const CALENDAR_EVERY: Duration = Duration::from_secs(30 * 60);
const MAIL_EVERY: Duration = Duration::from_secs(15 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
const READING: &str = "Reading now.";
const NOT_SAVED: &str = "Connected sources could not be saved.";

pub struct Linked {
    store: Option<SourceStore>,
    notes: HashMap<SourceKind, String>,
    busy: Vec<SourceKind>,
    due: HashMap<SourceKind, Instant>,
    armed: Vec<SourceKind>,
    etag: Option<String>,
}

fn every(kind: SourceKind) -> Duration {
    match kind {
        SourceKind::Calendar => CALENDAR_EVERY,
        SourceKind::Outlook | SourceKind::Thunderbird => MAIL_EVERY,
    }
}

fn flag(config: &pith_core::Config, kind: SourceKind) -> bool {
    match kind {
        SourceKind::Calendar => config.source_calendar,
        SourceKind::Outlook => config.source_outlook,
        SourceKind::Thunderbird => config.source_thunderbird,
    }
}

impl Linked {
    pub fn open(data_dir: Option<&Path>) -> Self {
        let store = data_dir.and_then(|dir| {
            SourceStore::open(
                dir.join(SOURCES_FILE),
                Box::new(DpapiVault),
                fetch::now().unsigned_abs(),
            )
            .inspect_err(|error| log(&format!("connected sources not loaded: {error}")))
            .ok()
        });
        Self {
            store,
            notes: HashMap::new(),
            busy: Vec::new(),
            due: HashMap::new(),
            armed: Vec::new(),
            etag: None,
        }
    }

    fn sources(&self) -> Arc<Sources> {
        Arc::new(Sources::new(
            self.store.as_ref().map_or(&[], |store| store.entries()),
        ))
    }

    fn detail(&self, kind: SourceKind, on: bool) -> String {
        if let Some(note) = self.notes.get(&kind) {
            return note.clone();
        }
        let Some(store) = self.store.as_ref().filter(|_| on) else {
            return String::new();
        };
        match store.synced(kind) {
            Some(at) => format!(
                "{} items, read {}.",
                store.count(kind),
                age_text(fetch::now().unsigned_abs(), at)
            ),
            None => "Waiting for the first read.".to_string(),
        }
    }

    fn calendar_name(&self) -> String {
        let link = self.store.as_ref().map_or("", SourceStore::calendar);
        match parse_link(link) {
            Ok(Some(Link::Web(_))) => "A private calendar link is saved.".to_string(),
            Ok(Some(Link::Path(path))) => Path::new(&path)
                .file_name()
                .and_then(|name| name.to_str())
                .map_or_else(String::new, |name| format!("Reading {name}.")),
            _ => String::new(),
        }
    }
}

impl App {
    pub(super) fn sources_view(&self) -> SourcesView {
        let config = self.prefs.saved();
        SourcesView {
            lines: SourceKind::ALL
                .into_iter()
                .map(|kind| SourceLine {
                    kind,
                    detail: self.linked.detail(kind, flag(config, kind)),
                })
                .collect(),
            calendar: self.linked.calendar_name(),
        }
    }

    pub(super) fn sources_changed(&mut self) {
        self.memories.set_sources(self.linked.sources());
        self.memory_changed();
        self.presenter.set_sources(self.sources_view());
        self.presenter.refresh_settings(&self.prefs);
    }

    pub(super) fn sync_sources(&mut self) {
        let saved = self.prefs.saved().clone();
        let mut changed = false;
        for kind in SourceKind::ALL {
            let wanted = flag(&saved, kind);
            let armed = self.linked.armed.contains(&kind);
            if wanted && !armed {
                self.linked.armed.push(kind);
                self.linked.due.insert(kind, Instant::now());
            } else if !wanted && armed {
                self.linked.armed.retain(|known| *known != kind);
                self.linked.due.remove(&kind);
                self.linked.notes.remove(&kind);
                if kind == SourceKind::Calendar {
                    self.linked.etag = None;
                }
                if let Some(store) = &mut self.linked.store
                    && let Err(error) = store.clear(kind)
                {
                    log(&format!("connected sources not saved: {error}"));
                }
                changed = true;
            }
        }
        if changed {
            self.sources_changed();
        }
    }

    pub(super) fn poll_sources(&mut self) {
        let now = Instant::now();
        for kind in SourceKind::ALL {
            let due = self.linked.due.get(&kind).is_some_and(|at| *at <= now);
            let usable = self.engine.config().uses_source(kind);
            if due && usable && !self.linked.busy.contains(&kind) {
                self.start_read(kind);
            }
        }
    }

    fn start_read(&mut self, kind: SourceKind) {
        let link = self
            .linked
            .store
            .as_ref()
            .map_or_else(String::new, |store| store.calendar().to_string());
        let etag = self
            .linked
            .etag
            .clone()
            .filter(|_| kind == SourceKind::Calendar);
        self.linked.busy.push(kind);
        self.linked.notes.insert(kind, READING.to_string());
        self.linked.due.remove(&kind);
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let result = fetch::pull(kind, &link, etag.as_deref());
            inbox.post(Inbound::Synced(kind, Box::new(result)));
        });
        self.presenter.set_sources(self.sources_view());
        self.presenter.refresh_settings(&self.prefs);
    }

    pub(super) fn sources_read(&mut self, kind: SourceKind, result: Result<Option<Pull>, String>) {
        self.linked.busy.retain(|known| *known != kind);
        self.linked.notes.remove(&kind);
        if !flag(self.prefs.saved(), kind) {
            return;
        }
        let now = fetch::now().unsigned_abs();
        let wait = match result {
            Ok(pulled) => {
                if let Some(store) = &mut self.linked.store {
                    let entries = match pulled {
                        Some(pull) => {
                            if kind == SourceKind::Calendar {
                                self.linked.etag = pull.etag;
                            }
                            pull.entries
                        }
                        None => store
                            .entries()
                            .iter()
                            .filter(|entry| entry.kind == kind)
                            .cloned()
                            .collect(),
                    };
                    log(&format!("{} read: {} items", kind.label(), entries.len()));
                    if let Err(error) = store.replace(kind, entries, now) {
                        log(&format!("connected sources not saved: {error}"));
                        self.linked.notes.insert(kind, NOT_SAVED.to_string());
                    }
                }
                every(kind)
            }
            Err(message) => {
                log(&format!("{} not read: {message}", kind.label()));
                self.linked.notes.insert(kind, message);
                RETRY_AFTER
            }
        };
        self.linked.due.insert(kind, Instant::now() + wait);
        self.sources_changed();
    }

    pub(super) fn set_calendar(&mut self, link: &str) {
        if let Err(message) = parse_link(link) {
            self.linked.notes.insert(SourceKind::Calendar, message);
            self.presenter.set_sources(self.sources_view());
            self.presenter.refresh_settings(&self.prefs);
            return;
        }
        self.linked.notes.remove(&SourceKind::Calendar);
        self.linked.etag = None;
        if let Some(store) = &mut self.linked.store
            && let Err(error) = store.set_calendar(link)
        {
            log(&format!("connected sources not saved: {error}"));
            self.presenter.notify(NOT_SAVED);
        }
        if self.linked.armed.contains(&SourceKind::Calendar) {
            self.linked.due.insert(SourceKind::Calendar, Instant::now());
        }
        self.presenter.set_sources(self.sources_view());
        self.presenter.refresh_settings(&self.prefs);
    }

    pub(super) fn forget_source(&mut self, kind: SourceKind) {
        self.change(Setting::Source(kind, false));
        if let Some(store) = &mut self.linked.store
            && let Err(error) = store.forget(kind)
        {
            log(&format!("connected sources not erased: {error}"));
            self.presenter.notify(NOT_SAVED);
        }
        self.linked.notes.remove(&kind);
        self.sources_changed();
    }

    pub(super) fn refresh_sources(&mut self) {
        for kind in SourceKind::ALL {
            if self.linked.armed.contains(&kind) {
                self.linked.due.insert(kind, Instant::now());
            }
        }
    }
}
