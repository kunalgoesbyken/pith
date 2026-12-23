use std::path::PathBuf;
use std::process::ExitCode;

use directories::BaseDirs;
use pith_core::{Config, Diagnostics, Observer, init_log, log, log_panics};
use pith_macos::{Launch, hardware, notify_blocking, os_name, run, single_instance, translocated};
use pith_shell::macos::APPS;
use pith_shell::{Inbound, Inbox, InsertPolicy, LaunchAgent, Start};

use crate::setup::{Cli, Extra, Paths, Roots, WorkerMessage, load_config, recommend, spawn_worker};

const OPEN_SETTINGS: &str = "--settings";
const DIAGNOSTICS: &str = "--diagnostics";
const HOME_VARIABLE: &str = "HOME";
const NOT_CHECKED: &str = "not checked (run from the command line)";
const SOCKET: &str = "pith.sock";
const AGENT_FOLDER: &[&str] = &["Library", "LaunchAgents"];
const AGENT_LABEL: &str = "com.pithtype.pith";
const FLAGS: &[Extra] = &[
    Extra {
        name: OPEN_SETTINGS,
        takes_value: false,
    },
    Extra {
        name: DIAGNOSTICS,
        takes_value: false,
    },
];

fn launch_agent() -> Option<LaunchAgent> {
    let folder = AGENT_FOLDER
        .iter()
        .fold(BaseDirs::new()?.home_dir().to_path_buf(), |path, part| {
            path.join(part)
        });
    let executable = std::env::current_exe().ok()?.to_str()?.to_string();
    let agent = LaunchAgent::new(folder, AGENT_LABEL, vec![executable]);
    if translocated() {
        log("running from a temporary location, start at login is left as it is");
    } else if let Err(error) = agent.refresh() {
        log(&format!("start at login not refreshed: {error}"));
    }
    Some(agent)
}

fn diagnostics() -> Result<(), String> {
    let roots = Roots::resolve(|_| false)?;
    let paths = Paths::of(&roots);
    let (config, status) = match Config::peek(&paths.config, &APPS) {
        Ok(config) => (config, NOT_CHECKED.to_string()),
        Err(_) => (
            Config::with_apps(&APPS),
            format!("{NOT_CHECKED}; config.toml has an error, defaults shown"),
        ),
    };
    let private: Vec<PathBuf> = std::env::var_os(HOME_VARIABLE)
        .map(PathBuf::from)
        .into_iter()
        .chain([roots.data.clone(), paths.config.clone()])
        .collect();
    let report = Diagnostics {
        os: &os_name(),
        status: &status,
        why: None,
        config: &config,
        recommended: hardware().recommended_model(),
        log: Some(&paths.log),
        private: &private,
    }
    .report();
    print!("{report}");
    Ok(())
}

fn start() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let cli = Cli::parse(&args, &[FLAGS])?;
    if cli.has(DIAGNOSTICS) {
        return diagnostics();
    }
    let roots = Roots::resolve(|_| false)?;
    let paths = Paths::of(&roots);
    let (inbox, receiver) = Inbox::channel();
    let instance = single_instance(&roots.data.join(SOCKET), inbox.clone())
        .map_err(|error| format!("single instance: {error}"));
    if matches!(instance, Ok(None)) {
        eprintln!("another instance is running, asked it to open its settings");
        return Ok(());
    }
    init_log(&paths.log);
    log_panics();
    let _instance = instance?;
    let config = load_config(&paths.config, &cli, &APPS)?;
    let recommended = recommend(hardware());
    let start = if cli.has(OPEN_SETTINGS) {
        Start::Home
    } else if paths.onboarded.exists() {
        Start::Tray
    } else {
        Start::Welcome(paths.onboarded.clone())
    };
    let events = inbox.clone();
    let worker = spawn_worker(&config, recommended, roots.folders(), move |message| {
        events.post(match message {
            WorkerMessage::Preparing(stage) => Inbound::Preparing(stage),
            WorkerMessage::Ready(status) => Inbound::Ready(
                status
                    .map(|ready| ready.name)
                    .map_err(|failure| failure.message),
            ),
            WorkerMessage::Done(generation, result) => Inbound::Done(generation, result),
        });
    });
    log("pith starting");
    run(
        config,
        Box::new(worker),
        inbox,
        receiver,
        Launch {
            config_path: paths.config.clone(),
            data_dir: Some(roots.data.clone()),
            recommended,
            start,
            insert: InsertPolicy::Auto,
            observer: Observer::default(),
            launch_agent: if roots.portable { None } else { launch_agent() },
        },
    )
}

pub fn launch() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            log(&format!("fatal: {error}"));
            notify_blocking(&error);
            ExitCode::FAILURE
        }
    }
}
