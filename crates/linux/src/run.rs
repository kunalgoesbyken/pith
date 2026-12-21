use std::io;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use pith_core::{Config, ModelPreset, log};
use pith_infer::Worker;
use pith_shell::{Current, Fault, Held, Inbound, Inbox, Ports, Quit, Reading, Report, TrayPanel};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::accessibility::{Consent, Reader};
use crate::apps::{APPS, inserts_by_paste};
use crate::error::ReaderError;
use crate::host::{Autostart, System, Tray, on_wayland, wayland_socket};
use crate::x11::DisplayError;
use crate::{wayland, x11};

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

fn withhold_paste_only(report: Report) -> Report {
    match report {
        Report::Reading(Reading::Field(field), served) if inserts_by_paste(&field.app) => {
            Report::Reading(Reading::Nothing, served)
        }
        other => other,
    }
}

pub fn run(
    config: Config,
    worker: Worker,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    options: Options,
) -> Result<(), RunError> {
    let held = Held::default();
    let current = Current::default();
    let backend = if wayland_socket() {
        wayland::backend(&inbox, &config)?
    } else {
        x11::backend(&inbox, &config, &held, &current)?
    };
    let quit = Quit::default();
    forward_signals(&inbox, &quit)?;
    let reports = inbox.clone();
    let cannot_paste = backend.paster.is_none();
    let fields = match Reader::spawn(
        config.clone(),
        options.consent,
        backend.monitors,
        backend.frames,
        held.clone(),
        &quit,
        Box::new(move |report| {
            let report = report.map(|report| {
                if cannot_paste {
                    withhold_paste_only(report)
                } else {
                    report
                }
            });
            reports.post(Inbound::Report(report));
        }),
    ) {
        Err(ReaderError::Stopped) if quit.is_requested() => return Ok(()),
        outcome => outcome?,
    };
    let tray = Tray::spawn(inbox.clone(), options.autostart);
    let ports = Ports {
        apps: &APPS,
        host: Box::new(System),
        inference: Box::new(worker),
        presenter: backend.presenter,
        fields: Box::new(fields),
        capture: backend.capture,
        paster: backend.paster,
        tray: tray.map(|tray| Box::new(tray) as Box<dyn TrayPanel + Send>),
        held,
        current,
    };
    pith_shell::run(config, ports, inbox, inbound, options.shell)?;
    Ok(())
}

pub fn install_gnome_extension() -> Result<String, String> {
    let message = wayland::install_gnome_extension()?;
    log(&format!(
        "installed the GNOME Shell extension on request: {message}"
    ));
    Ok(message)
}

pub fn unsupported_session() -> Option<String> {
    if wayland_socket() {
        return wayland::unsupported();
    }
    on_wayland().then(|| {
        "This is a Wayland session but WAYLAND_DISPLAY is not set, so Pith cannot reach the compositor. See the Linux section of the README."
            .to_string()
    })
}
