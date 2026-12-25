use std::process::ExitCode;

use pith_core::{init_log, log, log_panics};
use pith_linux::{
    APPS, Autostart, Consent, Options, hardware, install_gnome_extension, notify_blocking, os_name,
    run, single_instance, unsupported_session,
};
use pith_shell::Inbox;

use crate::e2e_flags;
use crate::setup::unix::{self, inbound};
use crate::setup::{Cli, Extra, Paths, Roots, load_config, recommend, spawn_worker};

const ALLOW_ACCESSIBILITY: &str = "--allow-accessibility";
const INSTALL_GNOME_EXTENSION: &str = "--install-gnome-extension";
const FLAGS: &[Extra] = &[
    Extra {
        name: ALLOW_ACCESSIBILITY,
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

fn gnome_extension() -> Result<(), String> {
    let roots = Roots::resolve(|_| false)?;
    init_log(&Paths::of(&roots).log);
    let message = install_gnome_extension()?;
    println!("{message}");
    Ok(())
}

fn start() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let cli = Cli::parse(&args, &[unix::FLAGS, FLAGS, e2e_flags::FLAGS])?;
    if cli.has(unix::DIAGNOSTICS) {
        return unix::diagnostics(&APPS, &os_name(), hardware().recommended_model());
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
    options.start = unix::start_view(&cli, &paths);
    let events = inbox.clone();
    let worker = spawn_worker(&config, recommended, roots.folders(), move |message| {
        events.post(inbound(message));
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
