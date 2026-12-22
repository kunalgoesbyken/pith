mod commands;
mod effects;
mod handle;
mod keyboard;
mod shell;
mod style;
mod timers;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use pith_core::{
    AppCatalog, Config, Engine, ModelPreset, Observer, PAUSE_FILE, PAUSE_KEPT_NOTICE, Preferences,
    Rect, StyleStore, UpdateWatch, set_aside_notice, take_set_aside,
};

use crate::current::Current;
use crate::fault::Fault;
use crate::field::{Fields, Paster};
use crate::held::Held;
use crate::host::{Host, Inference, TrayPanel};
use crate::inbox::{Inbound, Inbox};
use crate::input::Capture;
use crate::overlay::Presenter;

use effects::Effects;
use handle::Flow;
use keyboard::Keyboard;
use shell::Shell;
use timers::{Due, Timers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertPolicy {
    Auto,
    Accessibility,
    Clipboard,
}

impl InsertPolicy {
    fn via_accessibility(self) -> bool {
        self != Self::Clipboard
    }

    fn falls_back(self) -> bool {
        self == Self::Auto
    }
}

pub enum Start {
    Tray,
    Home,
    Welcome(PathBuf),
}

pub struct Options {
    pub data_dir: Option<PathBuf>,
    pub config_path: PathBuf,
    pub recommended: ModelPreset,
    pub start: Start,
    pub insert: InsertPolicy,
    pub observer: Observer,
    pub tray_place: &'static str,
}

impl Options {
    pub fn new(config_path: PathBuf, recommended: ModelPreset) -> Self {
        Self {
            data_dir: None,
            config_path,
            recommended,
            start: Start::Tray,
            insert: InsertPolicy::Auto,
            observer: Observer::default(),
            tray_place: "system tray",
        }
    }
}

pub struct Ports {
    pub apps: &'static AppCatalog,
    pub host: Box<dyn Host>,
    pub inference: Box<dyn Inference>,
    pub presenter: Box<dyn Presenter>,
    pub fields: Box<dyn Fields>,
    pub capture: Capture,
    pub paster: Option<Box<dyn Paster>>,
    pub tray: Option<Box<dyn TrayPanel + Send>>,
    pub held: Held,
    pub current: Current,
}

struct App {
    engine: Engine,
    prefs: Preferences,
    shell: Shell,
    keyboard: Keyboard,
    effects: Effects,
    timers: Timers,
    fields: Box<dyn Fields>,
    inference: Box<dyn Inference>,
    host: Box<dyn Host>,
    presenter: Box<dyn Presenter>,
    current: Current,
    field: Option<Rect>,
    style: Option<StyleStore>,
    updates: UpdateWatch,
    inbox: Inbox,
    tray_place: &'static str,
}

impl App {
    fn serve(&mut self, inbound: &Receiver<Inbound>) -> Result<(), Fault> {
        loop {
            self.fire_timers();
            let message = match self.timers.next() {
                Some(due) => inbound.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => inbound.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(message) => match self.handle(message) {
                    Flow::Continue => {}
                    Flow::Stop => return Ok(()),
                    Flow::Fail(error) => return Err(error),
                },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    fn fire_timers(&mut self) {
        for due in self.timers.take_due(Instant::now()) {
            match due {
                Due::Debounce(generation) => self.debounce_elapsed(generation),
                Due::KeyDeadline => self.fail_open(),
                Due::KeyPoll => self.poll_key(),
                Due::PauseCheck => self.expire_pause(),
                Due::UpdateCheck => self.scheduled_update_check(),
            }
        }
    }

    fn shutdown(mut self) {
        self.fail_open();
        self.presenter.hide();
        self.keyboard.stop();
        self.effects.finish();
    }
}

pub fn run(
    config: Config,
    ports: Ports,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    options: Options,
) -> Result<(), Fault> {
    let Ports {
        apps,
        host,
        inference,
        presenter,
        fields,
        capture,
        paster,
        tray,
        held,
        current,
    } = ports;
    let keyboard = Keyboard::new(&config.keymap(), capture, held);
    let style = style::open(options.data_dir.as_deref(), &config, apps);
    let mut prefs = Preferences::new(
        config,
        Some(options.config_path),
        options.recommended,
        false,
    );
    let pause_restored = options
        .data_dir
        .as_deref()
        .is_some_and(|dir| prefs.keep_pause_in(dir.join(PAUSE_FILE)));
    let effects = Effects::new(options.insert, options.observer, paster);
    let mut app = App {
        engine: Engine::new(prefs.effective()),
        prefs,
        shell: Shell::new(tray),
        keyboard,
        effects,
        timers: Timers::default(),
        fields,
        inference,
        host,
        presenter,
        current,
        field: None,
        style,
        updates: UpdateWatch::open(options.data_dir.as_deref()),
        inbox,
        tray_place: options.tray_place,
    };
    app.share_style();
    if let Some(notice) = set_aside_notice(&take_set_aside()) {
        app.host.notify(notice);
    }
    if pause_restored {
        app.host.notify(PAUSE_KEPT_NOTICE.to_string());
    }
    app.timers.start_update_check(Duration::ZERO);
    app.begin(options.start);
    let outcome = app.serve(&inbound);
    app.shutdown();
    outcome
}
