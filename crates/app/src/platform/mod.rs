#[cfg(windows)]
mod installer;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub(crate) use linux::launch;
#[cfg(target_os = "macos")]
pub(crate) use macos::launch;
#[cfg(windows)]
pub(crate) use windows::launch;
