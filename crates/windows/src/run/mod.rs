mod about;
mod ask;
mod commands;
mod confirm;
mod diagnostics;
mod dictation;
mod effects;
mod fetch;
mod inbox;
mod keyboard;
mod memory;
mod preferences;
mod presenter;
mod sources;
mod stats;
mod store_slot;
mod style;
mod waiting;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use pith_core::{
    CRASH_NOTICE, Config, Engine, Event, LANDING_GRACE, ModelPreset, Observer, PAUSE_FILE,
    PAUSE_KEPT_NOTICE, Preferences, RUNNING_MARKER, TrayCommand, UpdateWatch, begin_run, end_run,
    set_aside_notice, take_set_aside,
};
use pith_infer::{Folders, Updater, Worker};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::control::{Signal, arm_session_end, control_window, next_signal};
use crate::field::events::Hooks;
use crate::field::faults::Faults;
use crate::field::glance::Glance;
use crate::field::reader::{Reader, Source};
use crate::field::spell::Speller;
use crate::host::appearance::Appearance;
use crate::host::erase::{RELEASE_WAIT, erase};
use crate::host::power;
use crate::input::clipboard::finish as finish_pastes;
use crate::overlay::Overlay;
use crate::sources::Gateway;
use crate::ui::release_resources;
use crate::voice::AudioInput;

use about::About;
use ask::Asking;
use confirm::Confirm;
use dictation::Dictation;
use effects::Effects;
pub use inbox::{Inbound, Inbox};
use keyboard::Keyboard;
use memory::Memories;
use presenter::{Presenter, Wanted};
use sources::Linked;
use style::Style;
use waiting::Waiting;

const STORES_EVERY: Duration = Duration::from_secs(10);
const CLIPBOARD_WAIT: Duration = Duration::from_secs(2);
const TIMER_POLL: usize = 1;
const TIMER_DEBOUNCE: usize = 2;
const TIMER_REARM: usize = 3;
const TIMER_REPLACE: usize = 4;
const TIMER_DICTATE: usize = 5;
const TIMER_DICTATE_IDLE: usize = 6;
const TIMER_ASK_FOCUS: usize = 7;
const TIMER_KEYS: usize = 8;
const TIMER_LANDING: usize = 9;
const LANDING_SLACK_MS: u32 = 100;
const LANDING_CHECK_MS: u32 = LANDING_GRACE.as_millis() as u32 + LANDING_SLACK_MS;
const MIN_POLL_MS: u32 = 16;

pub enum InsertMode {
    Paste,
    Custom(Box<dyn Fn(String)>),
}

pub enum Start {
    Tray,
    Home,
    Onboarding(PathBuf),
}

pub struct Options {
    pub source: Source,
    pub insert: InsertMode,
    pub tray: bool,
    pub poll_ms: u32,
    pub config_path: Option<PathBuf>,
    pub observer: Observer,
    pub global_keys: bool,
    pub start: Start,
    pub data_dir: Option<PathBuf>,
    pub recommended: ModelPreset,
    pub updater: Option<Arc<dyn Updater>>,
    pub audio: AudioInput,
    pub sources: Option<Arc<dyn Gateway>>,
    pub faults: Faults,
}

impl Options {
    fn folders(&self) -> Option<Folders> {
        let data = self.data_dir.clone()?;
        let config = self
            .config_path
            .as_deref()
            .and_then(Path::parent)
            .map_or_else(|| data.clone(), Path::to_path_buf);
        Some(Folders::new(config, data))
    }
}

struct App {
    control: HWND,
    engine: Engine,
    prefs: Preferences,
    keyboard: Keyboard,
    presenter: Presenter,
    effects: Effects,
    reader: Reader,
    glance: Glance,
    worker: Worker,
    speller: Option<Speller>,
    overlay: Overlay,
    data_dir: Option<PathBuf>,
    folders: Option<Folders>,
    erasing: Option<PathBuf>,
    confirming: VecDeque<Confirm>,
    style: Style,
    about: About,
    memories: Memories,
    linked: Linked,
    waiting: Waiting,
    dictation: Dictation,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    source: Source,
    asking: Option<Asking>,
    reading: bool,
    ask_key_reported: bool,
    updates: UpdateWatch,
    updater: Option<Arc<dyn Updater>>,
    stores_tended: Instant,
    running_marker: Option<PathBuf>,
}

impl App {
    fn new(
        control: HWND,
        config: Config,
        reader: Reader,
        glance: Glance,
        worker: Worker,
        (inbox, inbound): (Inbox, Receiver<Inbound>),
        options: Options,
    ) -> windows::core::Result<Self> {
        let appearance = Appearance::detect();
        let speller = Speller::spawn(options.faults.clone(), {
            let spelled = inbox.clone();
            move |generation, spelling| spelled.post(Inbound::Spelled(generation, spelling))
        });
        let folders = options.folders();
        let presenter = Presenter::new(&config, &options, appearance);
        let mut prefs = Preferences::new(
            config.clone(),
            options.config_path,
            options.recommended,
            speller.is_some(),
        )
        .with_text_replacing();
        preferences::read_power(&mut prefs);
        let pause_restored = options
            .data_dir
            .as_deref()
            .is_some_and(|dir| prefs.keep_pause_in(dir.join(PAUSE_FILE)));
        let running_marker = options
            .data_dir
            .as_deref()
            .map(|dir| dir.join(RUNNING_MARKER));
        let crashed = running_marker.as_deref().is_some_and(begin_run);
        let mut app = Self {
            control,
            overlay: Overlay::create(config.ghost_opacity, appearance, config.hide_from_capture)?,
            keyboard: Keyboard::new(&config.keymap(), control, options.global_keys),
            presenter,
            effects: Effects::new(options.insert, inbox.clone(), options.observer),
            engine: Engine::new(prefs.effective()).with_space_recovery(),
            prefs,
            reader,
            glance,
            worker,
            speller,
            style: Style::open(options.data_dir.as_deref()),
            about: About::open(options.data_dir.as_deref()),
            memories: Memories::open(options.data_dir.as_deref()),
            linked: Linked::open(options.data_dir.as_deref(), options.sources),
            waiting: Waiting::open(options.data_dir.as_deref()),
            dictation: Dictation::new(options.audio),
            updates: UpdateWatch::open(options.data_dir.as_deref()),
            updater: options.updater,
            data_dir: options.data_dir,
            folders,
            erasing: None,
            confirming: VecDeque::new(),
            inbox,
            inbound,
            source: options.source,
            asking: None,
            reading: false,
            stores_tended: Instant::now(),
            ask_key_reported: false,
            running_marker,
        };
        app.keyboard.set_trigger(config.enabled);
        app.keyboard.set_toggle(true);
        app.keyboard.set_ask(app.engine.config().uses_ask());
        app.hold_ask_key();
        if app.prefs.paused() {
            app.sync();
        }
        app.reader.poke();
        app.glance.set_config(&app.prefs.effective());
        app.forget_excluded_style();
        app.style_changed();
        app.about_changed();
        app.forget_excluded_memory();
        app.memory_changed();
        app.sync_sources();
        app.sources_changed();
        app.publish_waiting();
        app.sync_meaning();
        app.sync_dictation();
        app.say_what_happened(crashed, pause_restored);
        Ok(app)
    }

    fn say_what_happened(&self, crashed: bool, pause_restored: bool) {
        if crashed {
            self.presenter.notify(CRASH_NOTICE);
        }
        if pause_restored {
            self.presenter.notify(PAUSE_KEPT_NOTICE);
        }
        self.announce_set_aside();
        self.presenter.remind_autostart();
    }

    pub(super) fn announce_set_aside(&self) {
        if let Some(notice) = set_aside_notice(&take_set_aside()) {
            self.presenter.notify(&notice);
        }
    }

    fn mark_stopped(&self) {
        if let Some(marker) = &self.running_marker {
            end_run(marker);
        }
    }

    fn set_timer(&self, timer: usize, milliseconds: u32) {
        unsafe {
            SetTimer(Some(self.control), timer, milliseconds, None);
        }
    }

    fn kill_timer(&self, timer: usize) {
        unsafe {
            let _ = KillTimer(Some(self.control), timer);
        }
    }

    fn signal(&mut self, signal: Signal) -> bool {
        match signal {
            Signal::Wake => return self.drain(),
            Signal::Timer(TIMER_POLL) => return self.poll(),
            Signal::Timer(TIMER_DEBOUNCE) => self.debounce_elapsed(),
            Signal::Timer(TIMER_REARM) => self.rearm(),
            Signal::Timer(TIMER_REPLACE) => self.replace_timed_out(),
            Signal::Timer(TIMER_DICTATE) => self.dictation_tick(),
            Signal::Timer(TIMER_DICTATE_IDLE) => self.dictation_idle(),
            Signal::Timer(TIMER_ASK_FOCUS) => self.ask_focus(),
            Signal::Timer(TIMER_KEYS) => self.keys_unanswered(),
            Signal::Timer(TIMER_LANDING) => self.landing_check(),
            Signal::Timer(_) => {}
            Signal::Power => self.power_changed(),
            Signal::Locked => self.session_ended(),
            Signal::SessionEnd => self.end_session(),
            Signal::Appearance => self.appearance_changed(),
            Signal::Hotkey(id) => self.hotkey_pressed(id),
            Signal::Reveal => {
                self.command(TrayCommand::Open);
            }
            Signal::Quit => return true,
        }
        false
    }

    fn session_ended(&mut self) {
        self.close_ask();
        self.abandon_dictation();
        self.dispatch(Event::Field(None));
        self.dispatch(Event::Wipe);
    }

    fn appearance_changed(&mut self) {
        let appearance = Appearance::detect();
        self.overlay.set_appearance(appearance);
        self.presenter.set_appearance(appearance, &self.prefs);
    }

    fn poll(&mut self) -> bool {
        self.collect_stats();
        self.expire_pause();
        self.engine.forget_stale(Instant::now());
        self.lapse_auto_pauses();
        self.save_memory(false);
        self.refresh_memory_ages();
        self.tend_stores();
        self.poll_sources();
        self.scheduled_update_check();
        self.presenter.poll(&self.prefs);
        if self.engine.config().enabled {
            self.reader.tick();
        }
        self.drain()
    }

    fn tend_stores(&mut self) {
        if self.stores_tended.elapsed() < STORES_EVERY {
            return;
        }
        self.stores_tended = Instant::now();
        self.reopen_memory();
        self.reopen_sources();
        self.reopen_waiting();
        self.reopen_about();
        self.reopen_style();
        self.announce_set_aside();
        self.about.expire_copies();
        self.style.expire_copies();
        self.memories.expire_copies();
        self.linked.expire_copies();
        self.waiting.expire_copies();
        if let Some(path) = self.prefs.config_path() {
            pith_core::expire_copies(path);
        }
    }

    fn serve(&mut self) -> bool {
        if self.ui_events() {
            return true;
        }
        self.ask_events();
        while let Some(signal) = next_signal() {
            if self.signal(signal) {
                return true;
            }
        }
        match self.presenter.finish_onboarding(&self.prefs) {
            Some(Wanted::Retry) => self.retry_model(),
            Some(Wanted::File(file)) => self.use_model_file(file),
            None => {}
        }
        if self.presenter.practice_suggestion_wanted() {
            self.suggest_now();
        }
        self.tray_commands()
    }

    fn release_downloads(&mut self) {
        self.dictation.release();
        self.memories.release();
        let deadline = Instant::now() + RELEASE_WAIT;
        self.dictation.finish_by(deadline);
        self.memories.finish_by(deadline);
    }

    fn end_session(&mut self) {
        self.collect_stats();
        self.persist_everything();
        self.mark_stopped();
    }

    fn persist_everything(&mut self) {
        if self.erasing.is_none() {
            self.presenter.flush_stats();
            self.save_memory(true);
            self.save_sources();
        }
    }

    fn shutdown(mut self) {
        finish_pastes(CLIPBOARD_WAIT);
        self.collect_stats();
        self.persist_everything();
        self.mark_stopped();
        self.overlay.hide();
        self.keyboard.stop();
        if self.erasing.is_some() {
            self.release_downloads();
        }
        let keep: Vec<PathBuf> = self
            .prefs
            .config_path()
            .map(Path::to_path_buf)
            .into_iter()
            .chain(
                self.prefs
                    .saved()
                    .models_dir
                    .as_ref()
                    .and_then(|_| self.models_folder()),
            )
            .collect();
        match self.erasing {
            Some(dir) => erase(&dir, &keep, self.worker),
            None => drop(self.worker),
        }
    }
}

fn pump(app: &RefCell<App>) {
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        let handled = {
            let app = app.borrow();
            app.presenter.handles_dialog(&message) || app.ask_handles(&message)
        };
        if !handled {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if app.borrow_mut().serve() || confirmed_to_quit(app) {
            break;
        }
    }
}

fn confirmed_to_quit(app: &RefCell<App>) -> bool {
    loop {
        let Some((what, owner)) = app.borrow_mut().next_confirmation() else {
            return false;
        };
        if what.ask(owner) && app.borrow_mut().confirmed(what) {
            return true;
        }
    }
}

pub fn run(
    config: Config,
    worker: Worker,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    options: Options,
) -> windows::core::Result<()> {
    let control = control_window()?;
    inbox.attach(control);
    let snapshots = inbox.clone();
    let reader = Reader::spawn_with(
        options.source,
        config.clone(),
        options.faults.clone(),
        Box::new(move |snapshot, served| {
            snapshots.post(Inbound::Snapshot(snapshot.map(Box::new), served))
        }),
    );
    let seen = inbox.clone();
    let glance = Glance::spawn(
        options.source,
        Box::new(move |glimpse| seen.post(Inbound::Seen(glimpse))),
    );
    let left = inbox.clone();
    let _hooks = Hooks::install(reader.changes(), move || left.post(Inbound::Left));
    let _power_watch = power::watch(control);
    unsafe {
        SetTimer(
            Some(control),
            TIMER_POLL,
            options.poll_ms.max(MIN_POLL_MS),
            None,
        );
    }
    let open_home = matches!(options.start, Start::Home);
    let mut app = App::new(
        control,
        config,
        reader,
        glance,
        worker,
        (inbox, inbound),
        options,
    )?;
    if open_home {
        app.command(TrayCommand::Open);
    }
    let app = Rc::new(RefCell::new(app));
    let weak = Rc::downgrade(&app);
    let armed = arm_session_end(move || {
        weak.upgrade()
            .and_then(|app| app.try_borrow_mut().ok().map(|mut app| app.end_session()))
            .is_some()
    });
    pump(&app);
    drop(armed);
    if let Ok(app) = Rc::try_unwrap(app) {
        app.into_inner().shutdown();
    }
    release_resources();
    Ok(())
}
