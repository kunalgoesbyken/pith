mod hardware;
mod single;

use std::path::Path;
use std::process::Command;

use pith_core::{Config, log};
use pith_shell::mac::inserts_by_paste;
use pith_shell::{Host, ensure_config};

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

pub struct MacHost;

fn local_clock() -> Option<(u32, u32)> {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
    let converted = unsafe { libc::localtime_r(&now, local.as_mut_ptr()) };
    if converted.is_null() {
        return None;
    }
    let local = unsafe { local.assume_init() };
    Some((
        u32::try_from(local.tm_hour).ok()?,
        u32::try_from(local.tm_min).ok()?,
    ))
}

impl Host for MacHost {
    fn notify(&self, text: String) {
        std::thread::spawn(move || {
            let mut command = Command::new(NOTIFIER);
            for line in NOTIFY_SCRIPT.iter().filter(|line| !line.is_empty()) {
                command.arg("-e").arg(line);
            }
            match command.arg(&text).status() {
                Ok(status) if status.success() => {}
                Ok(status) => log(&format!("notice not shown: {status}")),
                Err(error) => log(&format!("notice not shown: {error}")),
            }
        });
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
        inserts_by_paste(app)
    }
}
