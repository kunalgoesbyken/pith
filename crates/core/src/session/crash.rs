use std::io::ErrorKind;
use std::path::Path;

use crate::files::write_atomically;
use crate::log::log;

pub const RUNNING_MARKER: &str = "running";
pub const CRASH_NOTICE: &str = "Pith closed unexpectedly last time. In Settings, Privacy and data, Copy diagnostics shows what it logged.";

pub fn begin_run(marker: &Path) -> bool {
    let unclean = marker.exists();
    if let Err(error) = write_atomically(marker, "running") {
        log(&format!("run marker not written: {error}"));
    }
    unclean
}

pub fn end_run(marker: &Path) {
    match std::fs::remove_file(marker) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            log(&format!("run marker not removed: {error}"));
        }
        _ => {}
    }
}
