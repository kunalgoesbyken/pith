use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use pith_core::{Config, ModelPreset, Observer, log};
use pith_shell::macos::APPS;
use pith_shell::{
    Capture, Current, Fault, Geometry, Held, Host, Inbound, Inbox, Inference, InsertPolicy,
    LaunchAgent, Options, Overlay, PollingFields, Ports, Start, forward_signals, run as run_shell,
    unsupported_notice,
};

use crate::ax::Ax;
use crate::consent::{self, Standing};
use crate::events::MacKeys;
use crate::host::MacosHost;
use crate::overlay::{self, MacBackdrop, MacCanvas, MacMonitors};
use crate::paste::MacPaster;
use crate::permission::{self, Problem};
use crate::screens;
use crate::tray::{self, MacTray};

const TRAY_PLACE: &str = "menu bar";
const ACCESSIBILITY_NOTICE: &str = "Pith needs Accessibility access. Allow it in System Settings, Privacy & Security, Accessibility.";

pub struct Launch {
    pub config_path: PathBuf,
    pub data_dir: Option<PathBuf>,
    pub recommended: ModelPreset,
    pub start: Start,
    pub insert: InsertPolicy,
    pub observer: Observer,
    pub launch_agent: Option<LaunchAgent>,
}

fn ports(
    config: &Config,
    inference: Box<dyn Inference + Send>,
    inbox: &Inbox,
    geometry: Geometry,
) -> Result<Ports, Fault> {
    let reports = inbox.clone();
    let reader_geometry = geometry.clone();
    let fields = PollingFields::spawn(
        move || Ax::new(reader_geometry),
        config.clone(),
        std::process::id(),
        move |report| reports.post(Inbound::Report(report)),
    )?;
    let current = Current::default();
    Ok(Ports {
        apps: &APPS,
        host: Box::new(MacosHost),
        inference,
        presenter: Box::new(Overlay::new(
            Box::new(MacCanvas::new(geometry.clone())),
            Box::new(MacMonitors(geometry)),
            Box::new(MacBackdrop),
            config.ghost_opacity,
        )),
        fields: Box::new(fields),
        capture: Capture::new(MacKeys::start(inbox.clone())),
        paster: Some(Box::new(MacPaster::new(current.clone(), inbox.clone()))),
        tray: Some(Box::new(MacTray)),
        held: Held::default(),
        current,
    })
}

pub fn run(
    config: Config,
    inference: Box<dyn Inference + Send>,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    launch: Launch,
) -> Result<(), String> {
    let marker = MainThreadMarker::new().ok_or("Pith must start on the main thread")?;
    let application = NSApplication::sharedApplication(marker);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    if let Some(folder) = &launch.data_dir {
        consent::keep_record_in(folder.clone());
    }
    match consent::standing() {
        Standing::Trusted => consent::remember(),
        Standing::FirstRun => {
            consent::request();
            MacosHost.notify(ACCESSIBILITY_NOTICE.to_string());
        }
        Standing::Stale => permission::raise(Problem::Stale),
        Standing::Revoked => permission::raise(Problem::Revoked),
    }
    if let Some(text) = unsupported_notice(&config, "macOS") {
        MacosHost.notify(text);
    }
    let geometry = Geometry::default();
    geometry.set(screens::measure(marker));
    screens::keep_fresh(geometry.clone());
    overlay::install(marker);
    tray::install(marker, inbox.clone(), launch.launch_agent);
    forward_signals(&inbox, None).map_err(|error| format!("signal handlers: {error}"))?;
    let mut options = Options::new(launch.config_path, launch.recommended);
    options.data_dir = launch.data_dir;
    options.start = launch.start;
    options.insert = launch.insert;
    options.observer = launch.observer;
    options.tray_place = TRAY_PLACE;
    std::thread::Builder::new()
        .name("pith-loop".into())
        .spawn(move || {
            let outcome = ports(&config, inference, &inbox, geometry)
                .and_then(|ports| run_shell(config, ports, inbox, inbound, options));
            let code = match outcome {
                Ok(()) => 0,
                Err(error) => {
                    log(&format!("fatal: {error}"));
                    eprintln!("{error}");
                    1
                }
            };
            std::process::exit(code);
        })
        .map_err(|error| format!("loop thread: {error}"))?;
    application.run();
    Ok(())
}
