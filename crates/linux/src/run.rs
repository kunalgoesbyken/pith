use std::io;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use pith_core::{Config, ModelPreset, log};
use pith_infer::Worker;
use pith_shell::{Capture, Current, Fault, Held, Inbound, Inbox, Paster, Ports, Quit, TrayPanel};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::accessibility::{Consent, Reader};
use crate::apps::APPS;
use crate::error::ReaderError;
use crate::host::{Autostart, System, Tray};
use crate::x11::{Clipboard, Desktop, Display, DisplayError, Grabs, listen, overlay};

#[derive(Debug)]
pub enum RunError {
    Display(DisplayError),
    Reader(ReaderError),
    Signals(io::Error),
    Shell(Fault),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Display(error) => write!(f, "{error}"),
            Self::Reader(error) => write!(f, "{error}"),
            Self::Signals(error) => write!(f, "signal handlers: {error}"),
            Self::Shell(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RunError {}

impl From<DisplayError> for RunError {
    fn from(error: DisplayError) -> Self {
        Self::Display(error)
    }
}

impl From<ReaderError> for RunError {
    fn from(error: ReaderError) -> Self {
        Self::Reader(error)
    }
}

impl From<io::Error> for RunError {
    fn from(error: io::Error) -> Self {
        Self::Signals(error)
    }
}

impl From<Fault> for RunError {
    fn from(error: Fault) -> Self {
        Self::Shell(error)
    }
}

pub struct Options {
    pub consent: Option<Consent>,
    pub autostart: Option<Autostart>,
    shell: pith_shell::Options,
}

impl Options {
    pub fn new(consent: Option<Consent>, config_path: PathBuf, recommended: ModelPreset) -> Self {
        Self {
            consent,
            autostart: None,
            shell: pith_shell::Options::new(config_path, recommended),
        }
    }
}

impl Deref for Options {
    type Target = pith_shell::Options;

    fn deref(&self) -> &Self::Target {
        &self.shell
    }
}

impl DerefMut for Options {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.shell
    }
}

fn forward_signals(inbox: &Inbox, quit: &Quit) -> io::Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
    let (inbox, quit) = (inbox.clone(), quit.clone());
    std::thread::spawn(move || {
        for _ in signals.forever() {
            quit.request();
            inbox.post(Inbound::Quit);
        }
    });
    Ok(())
}

pub fn run(
    config: Config,
    worker: Worker,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    options: Options,
) -> Result<(), RunError> {
    let display = Display::connect()?;
    let desktop = Desktop::new(display.clone())?;
    let grabs = Grabs::new(display.clone())?;
    let held = Held::default();
    let presenter = overlay(display.clone(), desktop.clone(), config.ghost_opacity)?;
    let current = Current::default();
    let paster = Clipboard::spawn(
        current.clone(),
        {
            let unpasted = inbox.clone();
            move || unpasted.post(Inbound::Unpasted)
        },
        {
            let failures = inbox.clone();
            move |error| failures.post(Inbound::Failed(Fault::of(error)))
        },
    )
    .map_err(|error| log(&format!("clipboard unavailable: {error}")))
    .ok();
    let (keys, closed) = (inbox.clone(), inbox.clone());
    let _listener = listen(
        display,
        grabs.clone(),
        desktop.clone(),
        held.clone(),
        move |stroke| keys.post(Inbound::Key(stroke)),
        move |error| closed.post(Inbound::Failed(Fault::of(error))),
    );
    let quit = Quit::default();
    forward_signals(&inbox, &quit)?;
    let reports = inbox.clone();
    let fields = match Reader::spawn(
        config.clone(),
        options.consent,
        desktop,
        held.clone(),
        &quit,
        Box::new(move |report| reports.post(Inbound::Report(report))),
    ) {
        Err(ReaderError::Stopped) if quit.is_requested() => return Ok(()),
        outcome => outcome?,
    };
    let tray = Tray::spawn(inbox.clone(), options.autostart);
    let ports = Ports {
        apps: &APPS,
        host: Box::new(System),
        inference: Box::new(worker),
        presenter: Box::new(presenter),
        fields: Box::new(fields),
        capture: Capture::new(grabs),
        paster: paster.map(|paster| Box::new(paster) as Box<dyn Paster>),
        tray: tray.map(|tray| Box::new(tray) as Box<dyn TrayPanel + Send>),
        held,
        current,
    };
    pith_shell::run(config, ports, inbox, inbound, options.shell)?;
    Ok(())
}
