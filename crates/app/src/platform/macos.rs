use std::process::ExitCode;

use directories::BaseDirs;
use pith_core::{Observer, init_log, log, log_panics};
use pith_macos::{Launch, hardware, notify_blocking, os_name, run, single_instance, translocated};
use pith_shell::macos::APPS;
use pith_shell::{Inbox, InsertPolicy, LaunchAgent};

use crate::setup::unix::{self, inbound};
use crate::setup::{Cli, Paths, Roots, load_config, recommend, spawn_worker};

const SOCKET: &str = "pith.sock";
const AGENT_FOLDER: &[&str] = &["Library", "LaunchAgents"];
const AGENT_LABEL: &str = "com.pithtype.pith";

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

fn start() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let cli = Cli::parse(&args, &[unix::FLAGS])?;
    if cli.has(unix::DIAGNOSTICS) {
        return unix::diagnostics(&APPS, &os_name(), hardware().recommended_model());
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
    let start = unix::start_view(&cli, &paths);
    let events = inbox.clone();
    let worker = spawn_worker(&config, recommended, roots.folders(), move |message| {
        events.post(inbound(message));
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
