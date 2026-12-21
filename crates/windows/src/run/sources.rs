use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pith_core::{Link, Setting, SourceKind, SourceStore, Sources, age_text, log, parse_link};

use super::store_slot::StoreSlot;
use super::{App, Inbound};
use crate::host::clock::DAY;
use crate::host::vault::DpapiVault;
use crate::settings::{SourceLine, SourcesView};
use crate::sources::{self as fetch, Gateway, Live, Pull};

const SOURCES_FILE: &str = "sources.bin";
const CALENDAR_EVERY: Duration = Duration::from_secs(30 * 60);
const MAIL_EVERY: Duration = Duration::from_secs(15 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
const AGE_CHECK_EVERY: Duration = Duration::from_secs(30);
const MAX_STRANDED: usize = 3;
const READING: &str = "Reading now.";
const NOT_SAVED: &str = "Connected sources could not be saved.";

struct Flight {
    id: u64,
    day: i64,
    since: Instant,
}

struct Hung {
    id: u64,
    since: Instant,
}

struct Tag {
    text: String,
    day: i64,
}

pub struct Linked {
    store: StoreSlot<SourceStore>,
    notes: HashMap<SourceKind, String>,
    busy: HashMap<SourceKind, Flight>,
    hung: HashMap<SourceKind, Hung>,
    stranded: HashMap<SourceKind, HashSet<u64>>,
    started: u64,
    due: HashMap<SourceKind, Instant>,
    armed: Vec<SourceKind>,
    etag: Option<Tag>,
    gateway: Arc<dyn Gateway>,
    aged_at: Instant,
}

fn open_store(path: &Path) -> Result<SourceStore, String> {
    SourceStore::open(
        path.to_path_buf(),
        Box::new(DpapiVault),
        fetch::now().unsigned_abs(),
    )
}

fn local_day(gateway: &dyn Gateway) -> i64 {
    fetch::zone().to_local(gateway.now()).div_euclid(DAY)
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
    pub fn open(data_dir: Option<&Path>, gateway: Option<Arc<dyn Gateway>>) -> Self {
        let store = StoreSlot::open(
            data_dir.map(|dir| dir.join(SOURCES_FILE)),
            "connected sources",
            open_store,
        );
        Self {
            store,
            notes: HashMap::new(),
            busy: HashMap::new(),
            hung: HashMap::new(),
            stranded: HashMap::new(),
            started: 0,
            due: HashMap::new(),
            armed: Vec::new(),
            etag: None,
            gateway: gateway.unwrap_or_else(|| Arc::new(Live)),
            aged_at: Instant::now(),
        }
    }

    pub fn expire_copies(&self) {
        self.store.expire_copies();
    }

    fn forget_kind(&mut self, kind: SourceKind, link_too: bool) -> Result<(), String> {
        match self.store.as_mut() {
            Some(store) if link_too => store.forget(kind),
            Some(store) => store.clear(kind),
            None => self.store.erase(SourceStore::erase),
        }
    }

    fn has_room(&self, kind: SourceKind) -> bool {
        self.stranded
            .get(&kind)
            .is_none_or(|ids| ids.len() < MAX_STRANDED)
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
                store.count(kind, self.gateway.now().unsigned_abs()),
                age_text(self.gateway.now().unsigned_abs(), at)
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
                self.linked.busy.remove(&kind);
                self.linked.notes.remove(&kind);
                if kind == SourceKind::Calendar {
                    self.linked.etag = None;
                }
                if let Err(error) = self.linked.forget_kind(kind, false) {
                    log(&format!("connected sources not saved: {error}"));
                }
                changed = true;
            }
        }
        if changed {
            self.sources_changed();
        }
    }

    pub(super) fn save_sources(&mut self) {
        if let Some(Err(error)) = self.linked.store.as_mut().map(SourceStore::flush) {
            log(&format!("connected sources not saved: {error}"));
        }
    }

    fn expire_sources(&mut self) {
        if self.linked.aged_at.elapsed() < AGE_CHECK_EVERY {
            return;
        }
        self.linked.aged_at = Instant::now();
        let Some(store) = self.linked.store.as_mut() else {
            return;
        };
        match store.expire(self.linked.gateway.now().unsigned_abs()) {
            Ok(true) => self.sources_changed(),
            Ok(false) => {}
            Err(error) => log(&format!("connected sources not saved: {error}")),
        }
    }

    pub(super) fn poll_sources(&mut self) {
        self.expire_sources();
        let now = Instant::now();
        let deadline = self.linked.gateway.deadline();
        for kind in SourceKind::ALL {
            let late = self
                .linked
                .busy
                .get(&kind)
                .is_some_and(|flight| flight.since + deadline <= now);
            if late {
                self.read_timed_out(kind);
            }
            let given_up = self
                .linked
                .hung
                .get(&kind)
                .is_some_and(|hung| hung.since + self.linked.gateway.hung_after() <= now);
            if given_up {
                self.stop_waiting(kind);
            }
            let due = self.linked.due.get(&kind).is_some_and(|at| *at <= now);
            let usable = self.engine.config().uses_source(kind) && self.linked.store.is_some();
            let free = !self.linked.busy.contains_key(&kind)
                && !self.linked.hung.contains_key(&kind)
                && self.linked.has_room(kind);
            if due && usable && free {
                self.start_read(kind);
            }
        }
    }

    fn read_timed_out(&mut self, kind: SourceKind) {
        if let Some(flight) = self.linked.busy.remove(&kind) {
            self.linked.hung.insert(
                kind,
                Hung {
                    id: flight.id,
                    since: Instant::now(),
                },
            );
        }
        log(&format!("{} did not answer in time", kind.label()));
        let minutes = self.linked.gateway.hung_after().as_secs().div_ceil(60);
        self.linked.notes.insert(
            kind,
            format!(
                "{} did not answer. Pith reads it again when it answers, or in {minutes} minutes if it never does.",
                kind.label()
            ),
        );
        self.linked.due.insert(kind, Instant::now() + RETRY_AFTER);
        self.presenter.set_sources(self.sources_view());
        self.presenter.refresh_settings(&self.prefs);
    }

    fn stop_waiting(&mut self, kind: SourceKind) {
        if let Some(hung) = self.linked.hung.remove(&kind) {
            self.linked
                .stranded
                .entry(kind)
                .or_default()
                .insert(hung.id);
        }
        log(&format!(
            "{} never answered, so Pith stopped waiting and reads it again",
            kind.label()
        ));
        self.linked.due.insert(kind, Instant::now());
    }

    fn start_read(&mut self, kind: SourceKind) {
        let link = self
            .linked
            .store
            .as_ref()
            .map_or_else(String::new, |store| store.calendar().to_string());
        let day = local_day(self.linked.gateway.as_ref());
        let etag = self
            .linked
            .etag
            .as_ref()
            .filter(|tag| kind == SourceKind::Calendar && tag.day == day)
            .map(|tag| tag.text.clone());
        self.linked.started += 1;
        let id = self.linked.started;
        self.linked.busy.insert(
            kind,
            Flight {
                id,
                day,
                since: Instant::now(),
            },
        );
        self.linked.notes.insert(kind, READING.to_string());
        self.linked.due.remove(&kind);
        let inbox = self.inbox.clone();
        let gateway = self.linked.gateway.clone();
        std::thread::spawn(move || {
            let result = fetch::pull(gateway.as_ref(), kind, &link, etag.as_deref());
            inbox.post(Inbound::Synced(kind, id, Box::new(result)));
        });
        self.presenter.set_sources(self.sources_view());
        self.presenter.refresh_settings(&self.prefs);
    }

    pub(super) fn sources_read(
        &mut self,
        kind: SourceKind,
        id: u64,
        result: Result<Option<Pull>, String>,
    ) {
        if self
            .linked
            .busy
            .get(&kind)
            .is_none_or(|flight| flight.id != id)
        {
            if self
                .linked
                .hung
                .get(&kind)
                .is_some_and(|hung| hung.id == id)
            {
                self.linked.hung.remove(&kind);
            }
            if let Some(ids) = self.linked.stranded.get_mut(&kind) {
                ids.remove(&id);
            }
            return;
        }
        let Some(flight) = self.linked.busy.remove(&kind) else {
            return;
        };
        self.linked.notes.remove(&kind);
        if !flag(self.prefs.saved(), kind) {
            return;
        }
        let now = self.linked.gateway.now().unsigned_abs();
        let wait = match result {
            Ok(pulled) => {
                if let Some(store) = self.linked.store.as_mut() {
                    let entries = match pulled {
                        Some(pull) => {
                            if kind == SourceKind::Calendar {
                                self.linked.etag = pull.etag.map(|text| Tag {
                                    text,
                                    day: flight.day,
                                });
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
        let changed = self
            .linked
            .store
            .as_ref()
            .is_none_or(|store| store.calendar() != link.trim());
        let saved = match self.linked.store.as_mut() {
            Some(store) => store.set_calendar(link),
            None => Err("the saved sources could not be opened".to_string()),
        };
        let cleared = if changed {
            self.linked.forget_kind(SourceKind::Calendar, false)
        } else {
            Ok(())
        };
        if changed {
            self.linked.busy.remove(&SourceKind::Calendar);
            self.linked.hung.remove(&SourceKind::Calendar);
        }
        if let Err(error) = saved.and(cleared) {
            log(&format!("connected sources not saved: {error}"));
            self.presenter.notify(NOT_SAVED);
        }
        if self.linked.armed.contains(&SourceKind::Calendar) {
            self.linked.due.insert(SourceKind::Calendar, Instant::now());
        }
        self.sources_changed();
    }

    pub(super) fn reopen_sources(&mut self) {
        if self.linked.store.reopen(open_store) {
            self.sources_changed();
        }
    }

    pub(super) fn forget_source(&mut self, kind: SourceKind) {
        self.change(Setting::Source(kind, false));
        if let Err(error) = self.linked.forget_kind(kind, true) {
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
