use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication};
use objc2_foundation::NSString;
use pith_core::log;

use crate::main_thread::later;

const OPENER: &str = "open";
const OPEN_BUTTON: &str = "Open System Settings";
const LATER_BUTTON: &str = "Not now";
const ACCESSIBILITY_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const INPUT_MONITORING_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";

#[derive(Clone, Copy)]
pub(crate) enum Problem {
    Stale,
    Revoked,
    InputMonitoring,
}

static RAISED: AtomicU8 = AtomicU8::new(0);

impl Problem {
    const fn bit(self) -> u8 {
        1u8 << self as u8
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Stale => "Pith needs Accessibility access again",
            Self::Revoked => "Accessibility access for Pith is off",
            Self::InputMonitoring => "Pith needs Input Monitoring access",
        }
    }

    const fn advice(self) -> &'static str {
        match self {
            Self::Stale => {
                "Pith was updated, and macOS ties the permission to the exact build, so it no longer trusts this one even if Pith is still ticked in the list. Open System Settings, Privacy & Security, Accessibility, select Pith, click the minus button, then open Pith again and allow it."
            }
            Self::Revoked => {
                "Pith cannot see what you type or accept a suggestion while it is off. Open System Settings, Privacy & Security, Accessibility and tick Pith. If it is ticked already, select it, click the minus button, then open Pith again and allow it."
            }
            Self::InputMonitoring => {
                "macOS did not let Pith watch the Tab key even though Accessibility is allowed. Open System Settings, Privacy & Security, Input Monitoring, tick Pith, then open Pith again."
            }
        }
    }

    const fn pane(self) -> &'static str {
        match self {
            Self::Stale | Self::Revoked => ACCESSIBILITY_PANE,
            Self::InputMonitoring => INPUT_MONITORING_PANE,
        }
    }
}

pub(crate) fn raise(problem: Problem) {
    if RAISED.fetch_or(problem.bit(), Ordering::SeqCst) & problem.bit() != 0 {
        return;
    }
    log(&format!("{}. {}", problem.title(), problem.advice()));
    later(move |marker| show(marker, problem));
}

pub(crate) fn clear(problem: Problem) {
    RAISED.fetch_and(!problem.bit(), Ordering::SeqCst);
}

fn show(marker: MainThreadMarker, problem: Problem) {
    let alert = NSAlert::new(marker);
    alert.setMessageText(&NSString::from_str(problem.title()));
    alert.setInformativeText(&NSString::from_str(problem.advice()));
    let _ = alert.addButtonWithTitle(&NSString::from_str(OPEN_BUTTON));
    let _ = alert.addButtonWithTitle(&NSString::from_str(LATER_BUTTON));
    #[allow(deprecated)]
    NSApplication::sharedApplication(marker).activateIgnoringOtherApps(true);
    if alert.runModal() == NSAlertFirstButtonReturn
        && let Err(error) = Command::new(OPENER).arg(problem.pane()).status()
    {
        log(&format!("{OPENER} did not start: {error}"));
    }
}
