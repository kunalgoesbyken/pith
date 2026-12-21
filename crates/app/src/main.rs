#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod e2e_flags;
mod platform;
mod setup;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn main() -> std::process::ExitCode {
    platform::launch()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("Pith runs on Windows, Linux and macOS.");
}
