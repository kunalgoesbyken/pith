use std::path::{Path, PathBuf};
use std::process::Command;

use pith_core::{Config, log};
use pith_shell::ensure_config;

const OPENER: &str = "xdg-open";

fn launch(path: PathBuf) {
    std::thread::spawn(move || match Command::new(OPENER).arg(&path).status() {
        Ok(status) if status.success() => {}
        Ok(status) => log(&format!("{OPENER} {}: {status}", path.display())),
        Err(error) => log(&format!("{OPENER} did not start: {error}")),
    });
}

pub fn open_config(path: &Path, config: &Config) {
    match ensure_config(path, config) {
        Ok(()) => launch(path.to_path_buf()),
        Err(error) => log(&format!("settings file not created: {error}")),
    }
}
