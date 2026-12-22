mod hardware;
mod single;

use std::path::Path;
use std::process::Command;

use pith_core::{Config, log};
use pith_shell::macos::APPS;
use pith_shell::{Host, ensure_config, local_clock};

pub use hardware::{hardware, os_name};
pub use single::{Instance, single_instance};

const NOTIFIER: &str = "osascript";
const NOTIFY_SCRIPT: [&str; 4] = [
    "on run argv",
    "display notification (item 1 of argv) with title \"Pith\"",
    "end run",
    "",
];
const OPENER: &str = "open";
const OPEN_AS_TEXT: &str = "-t";
const TRANSLOCATION_FOLDER: &str = "/AppTranslocation/";

pub fn translocated() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.to_str().map(|path| path.contains(TRANSLOCATION_FOLDER)))
        .unwrap_or(false)
}

pub struct MacosHost;

pub fn notify_blocking(text: &str) {
    let mut command = Command::new(NOTIFIER);
    for line in NOTIFY_SCRIPT.iter().filter(|line| !line.is_empty()) {
        command.arg("-e").arg(line);
    }
    match command.arg(text).status() {
        Ok(status) if status.success() => {}
        Ok(status) => log(&format!("notice not shown: {status}")),
        Err(error) => log(&format!("notice not shown: {error}")),
    }
}

impl Host for MacosHost {
    fn notify(&self, text: String) {
        std::thread::spawn(move || notify_blocking(&text));
    }

    fn open_config(&self, path: &Path, config: &Config) {
        if let Err(error) = ensure_config(path, config) {
            log(&format!("settings file not created: {error}"));
            return;
        }
        match Command::new(OPENER).arg(OPEN_AS_TEXT).arg(path).status() {
            Ok(status) if status.success() => {}
            Ok(status) => log(&format!("{OPENER} {}: {status}", path.display())),
            Err(error) => log(&format!("{OPENER} did not start: {error}")),
        }
    }

    fn local_clock(&self) -> Option<(u32, u32)> {
        local_clock()
    }

    fn inserts_by_paste(&self, app: &str) -> bool {
        APPS.inserts_by_paste(app)
    }
}
