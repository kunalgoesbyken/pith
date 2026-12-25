use std::collections::HashSet;
use std::io;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, PoisonError};

use pith_core::{Config, ModelPreset, log};
use pith_shell::{
    Current, Fault, Held, Inbound, Inbox, Inference, Ports, Quit, Reading, Report, TrayPanel,
    forward_signals, unsupported_notice,
};

use crate::accessibility::{Consent, Reader};
use crate::apps::APPS;
use crate::error::ReaderError;
use crate::host::{Autostart, LinuxHost, Tray, notify, on_wayland, wayland_socket};
use crate::x11::DisplayError;
use crate::{wayland, x11};

const PANEL_PLACE: &str = "top bar";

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

fn tell_once(app: &str, told: &Mutex<HashSet<String>>) {
    let first = told
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(app.to_string());
    if first {
        log(&format!(
            "not suggesting in {app}: it can only take text by paste and Pith has no paste on Wayland yet"
        ));
        notify(format!(
            "Pith does not suggest in {app} on Wayland yet. It can only insert there by pasting, and Pith has no paste on Wayland. Other apps are not affected."
        ));
    }
}

fn withhold_paste_only(report: Report, told: &Mutex<HashSet<String>>) -> Report {
    match report {
        Report::Reading(Reading::Field(field, _), served) if APPS.inserts_by_paste(&field.app) => {
            tell_once(&field.app, told);
            Report::Reading(Reading::Nothing, served)
        }
        other => other,
    }
}

fn tray_panel(inbox: &Inbox, options: &mut Options) -> Option<Box<dyn TrayPanel + Send>> {
    let panel = wayland_socket()
        .then(|| wayland::panel(inbox, options.autostart.as_ref()))
        .flatten();
    if panel.is_some() {
        options.shell.tray_place = PANEL_PLACE;
        return panel;
    }
    Tray::spawn(inbox.clone(), options.autostart.take())
        .map(|tray| Box::new(tray) as Box<dyn TrayPanel + Send>)
}

pub fn run(
    config: Config,
    inference: Box<dyn Inference + Send>,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    mut options: Options,
) -> Result<(), RunError> {
    let held = Held::default();
    let current = Current::default();
    let backend = if wayland_socket() {
        wayland::backend(&inbox, &config, options.data_dir.as_deref())?
    } else {
        x11::backend(&inbox, &config, &held, &current)?
    };
    if let Some(text) = unsupported_notice(&config, "Linux") {
        notify(text);
    }
    let quit = Quit::default();
    forward_signals(&inbox, Some(&quit))?;
    let reports = inbox.clone();
    let cannot_paste = backend.paster.is_none();
    let told = Mutex::new(HashSet::new());
    let fields = match Reader::spawn(
        config.clone(),
        options.consent.take(),
        backend.monitors,
        backend.frames,
        held.clone(),
        &quit,
        Box::new(move |report| {
            let report = report.map(|report| {
                if cannot_paste {
                    withhold_paste_only(report, &told)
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
    let tray = tray_panel(&inbox, &mut options);
    let ports = Ports {
        apps: &APPS,
        host: Box::new(LinuxHost),
        inference,
        presenter: backend.presenter,
        fields: Box::new(fields),
        capture: backend.capture,
        paster: backend.paster,
        tray,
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
