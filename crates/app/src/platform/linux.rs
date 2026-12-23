use std::path::PathBuf;
use std::process::ExitCode;

use pith_core::{Config, Diagnostics, init_log, log, log_panics};
use pith_linux::{
    APPS, Autostart, Consent, Options, hardware, install_gnome_extension, notify_blocking, os_name,
    run, single_instance, unsupported_session,
};
use pith_shell::{Inbound, Inbox, Start};

use crate::e2e_flags;
use crate::setup::{Cli, Extra, Paths, Roots, WorkerMessage, load_config, recommend, spawn_worker};

const ALLOW_ACCESSIBILITY: &str = "--allow-accessibility";
const OPEN_SETTINGS: &str = "--settings";
const DIAGNOSTICS: &str = "--diagnostics";
const INSTALL_GNOME_EXTENSION: &str = "--install-gnome-extension";
const HOME_VARIABLE: &str = "HOME";
const NOT_CHECKED: &str = "not checked (run from the command line)";
const FLAGS: &[Extra] = &[
    Extra {
        name: ALLOW_ACCESSIBILITY,
        takes_value: false,
    },
    Extra {
        name: OPEN_SETTINGS,
        takes_value: false,
    },
    Extra {
        name: DIAGNOSTICS,
        takes_value: false,
    },
    Extra {
        name: INSTALL_GNOME_EXTENSION,
        takes_value: false,
    },
];

fn autostart(cli: &Cli) -> Option<Autostart> {
    let autostart = Autostart::new(
        cli.has(ALLOW_ACCESSIBILITY)
            .then_some(ALLOW_ACCESSIBILITY)
            .as_slice(),
    )?;
    if let Err(error) = autostart.refresh() {
        log(&format!("start at login not refreshed: {error}"));
    }
    Some(autostart)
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

fn gnome_extension() -> Result<(), String> {
    let roots = Roots::resolve(|_| false)?;
    init_log(&Paths::of(&roots).log);
    let message = install_gnome_extension()?;
    println!("{message}");
    Ok(())
}

fn start() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let cli = Cli::parse(&args, &[FLAGS, e2e_flags::FLAGS])?;
    if cli.has(DIAGNOSTICS) {
        return diagnostics();
    }
    if cli.has(INSTALL_GNOME_EXTENSION) {
        return gnome_extension();
    }
    let roots = Roots::resolve(|_| false)?;
    let paths = Paths::of(&roots);
    let (inbox, receiver) = Inbox::channel();
    let instance =
        single_instance(inbox.clone()).map_err(|error| format!("single instance: {error}"));
    if matches!(instance, Ok(None)) {
        eprintln!("another instance is running, asked it to open its settings");
        return Ok(());
    }
    init_log(&paths.log);
    log_panics();
    if let Some(reason) = unsupported_session() {
        return Err(reason);
    }
    let instance = instance?;
    if let Some(reason) = instance.as_ref().and_then(|held| held.unchecked()) {
        log(&format!(
            "single instance not checked, running alone: {reason}"
        ));
    }
    let config = load_config(&paths.config, &cli, &APPS)?;
    let recommended = recommend(hardware());
    let mut options = Options::new(
        cli.has(ALLOW_ACCESSIBILITY).then(Consent::granted),
        paths.config.clone(),
        recommended,
    );
    options.data_dir = Some(roots.data.clone());
    e2e_flags::apply(&cli, &mut options)?;
    options.autostart = if roots.portable {
        None
    } else {
        autostart(&cli)
    };
    options.start = if cli.has(OPEN_SETTINGS) {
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
    run(config, Box::new(worker), inbox, receiver, options).map_err(|error| error.to_string())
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
