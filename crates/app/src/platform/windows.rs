use std::process::ExitCode;
use std::sync::Arc;

use pith_core::{Observer, init_log, log, log_panics};
use pith_infer::Updater;
use pith_windows::{
    APPS, AudioInput, BACKGROUND_FLAG, Inbound, Inbox, InsertMode, Options, Source, Start,
    ensure_start_menu_shortcut, hardware, refresh_start_with_windows, reveal_running_instance, run,
    single_instance,
};

use super::installer::{self, Installed};
use crate::setup::{Cli, Extra, Paths, Roots, WorkerMessage, load_config, recommend, spawn_worker};

const SINGLE_INSTANCE_NAME: &str = "Local\\PithSingleInstance";
const POLL_MS: u32 = 250;

fn start() -> Result<(), String> {
    let roots = Roots::resolve(installer::replaced_on_update)?;
    let paths = Paths::of(&roots);
    if !single_instance(SINGLE_INSTANCE_NAME) {
        eprintln!("another instance is running, asking it to show its window");
        reveal_running_instance();
        return Ok(());
    }
    init_log(&paths.log);
    log_panics();
    let args: Vec<String> = std::env::args().collect();
    let background = Extra {
        name: BACKGROUND_FLAG,
        takes_value: false,
    };
    let cli = Cli::parse(&args, &[&[background]])?;
    let config = load_config(&paths.config, &cli, &APPS)?;
    let installed = Installed::open();
    if let Some(installed) = &installed {
        installed.apply_pending(config.check_updates);
        if config.check_updates {
            installer::switch_to_avx_build();
        }
    }
    if !roots.portable {
        if let Err(error) = ensure_start_menu_shortcut() {
            log(&format!("start menu shortcut not created: {error}"));
        }
        if let Err(error) = refresh_start_with_windows() {
            log(&format!("start with Windows not refreshed: {error}"));
        }
    }
    let (inbox, receiver) = Inbox::channel();
    let recommended = recommend(hardware());
    let events = inbox.clone();
    let worker = spawn_worker(&config, recommended, roots.folders(), move |message| {
        events.post(match message {
            WorkerMessage::Preparing(stage) => Inbound::Preparing(stage),
            WorkerMessage::Ready(status) => Inbound::Ready(status),
            WorkerMessage::Done(generation, result) => Inbound::Done(generation, result),
        });
    });
    let start = if !paths.onboarded.exists() {
        Start::Onboarding(paths.onboarded.clone())
    } else if cli.has(BACKGROUND_FLAG) {
        Start::Tray
    } else {
        Start::Home
    };
    let options = Options {
        source: Source::Focused,
        insert: InsertMode::Paste,
        tray: true,
        poll_ms: POLL_MS,
        config_path: Some(paths.config.clone()),
        observer: Observer::default(),
        global_keys: true,
        start,
        data_dir: Some(roots.data.clone()),
        recommended,
        updater: installed.map(|installed| Arc::new(installed) as Arc<dyn Updater>),
        audio: AudioInput::Microphone,
        sources: None,
        faults: Default::default(),
    };
    log("pith starting");
    run(config, worker, inbox, receiver, options).map_err(|error| error.to_string())
}

pub fn launch() -> ExitCode {
    installer::run_hooks();
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            log(&format!("fatal: {error}"));
            ExitCode::FAILURE
        }
    }
}
