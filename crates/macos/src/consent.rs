use std::path::PathBuf;
use std::sync::OnceLock;

use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_core_graphics::{CGPreflightListenEventAccess, CGRequestListenEventAccess};
use pith_core::log;

const RECORD: &str = "accessibility-granted";
const VERSION: &str = env!("CARGO_PKG_VERSION");

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

pub(crate) enum Standing {
    Trusted,
    FirstRun,
    Stale,
    Revoked,
}

pub(crate) fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

pub(crate) fn request() -> bool {
    let key = unsafe { kAXTrustedCheckOptionPrompt };
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[CFBoolean::new(true)]);
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

pub(crate) fn listen_allowed() -> bool {
    CGPreflightListenEventAccess()
}

pub(crate) fn request_listen() -> bool {
    CGRequestListenEventAccess()
}

pub(crate) fn keep_record_in(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

fn record_path() -> Option<PathBuf> {
    FOLDER.get().map(|folder| folder.join(RECORD))
}

fn recorded() -> Option<String> {
    let text = std::fs::read_to_string(record_path()?).ok()?;
    Some(text.trim().to_string()).filter(|version| !version.is_empty())
}

pub(crate) fn remember() {
    let Some(path) = record_path() else {
        return;
    };
    if recorded().as_deref() == Some(VERSION) {
        return;
    }
    if let Err(error) = std::fs::write(&path, VERSION) {
        log(&format!("accessibility record not written: {error}"));
    }
}

pub(crate) fn standing() -> Standing {
    if trusted() {
        return Standing::Trusted;
    }
    match recorded() {
        None => Standing::FirstRun,
        Some(version) if version != VERSION => {
            log(&format!(
                "accessibility was allowed for version {version}, this is {VERSION}"
            ));
            Standing::Stale
        }
        Some(_) => Standing::Revoked,
    }
}
