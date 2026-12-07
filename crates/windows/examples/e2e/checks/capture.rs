use std::time::Duration;

use pith_core::{Setting, TrayCommand};
use pith_windows::KeyAction;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowDisplayAffinity, IsWindow, IsWindowVisible, PostMessageW, SW_HIDE,
    SW_SHOW, ShowWindow, WM_CLOSE,
};
use windows::core::w;

use crate::common::{capture, overlay_visible, overlay_window, png, window_rect};
use crate::harness::fixtures::PROSE;
use crate::harness::rig::Rig;

const LEFT_SKIP_PX: usize = 10;
const CHANNEL_DELTA: i32 = 24;
const HIDDEN_BELOW: f64 = 0.015;
const SHOWN_ABOVE: f64 = 0.03;
const WDA_NONE: u32 = 0;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;

struct Reading {
    changed: f64,
    affinity: u32,
    visible_to_user: bool,
    suggestion: String,
}

fn changed_share(shown: &[u8], baseline: &[u8], width: usize) -> f64 {
    let mut counted = 0usize;
    let mut changed = 0usize;
    let pixels = shown.as_chunks::<4>().0.iter();
    for (index, (a, b)) in pixels.zip(baseline.as_chunks::<4>().0).enumerate() {
        if index % width < LEFT_SKIP_PX {
            continue;
        }
        counted += 1;
        let differs = a[..3]
            .iter()
            .zip(&b[..3])
            .any(|(x, y)| (i32::from(*x) - i32::from(*y)).abs() > CHANNEL_DELTA);
        changed += usize::from(differs);
    }
    changed as f64 / counted.max(1) as f64
}

fn measure(rig: &mut Rig, mode: &str) -> Option<Reading> {
    let field = rig.a;
    let (_, suggestion) = rig.suggestion_for(field, &PROSE, 1)?;
    std::thread::sleep(Duration::from_millis(500));
    let hwnd = overlay_window().filter(|_| overlay_visible())?;
    let rect = window_rect(hwnd);
    let (width, height) = (
        (rect.right - rect.left) as usize,
        (rect.bottom - rect.top) as usize,
    );
    let mut affinity = 0u32;
    unsafe {
        let _ = GetWindowDisplayAffinity(hwnd, &mut affinity);
    }
    let visible_to_user = overlay_visible();
    let shown = capture(rect);
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(500));
    let baseline = capture(rect);
    for (name, pixels) in [("shown", &shown), ("gone", &baseline)] {
        let _ = std::fs::write(
            rig.out_dir.join(format!("e2e-capture-{mode}-{name}.png")),
            png(width as u32, height as u32, pixels),
        );
    }
    Some(Reading {
        changed: changed_share(&shown, &baseline, width),
        affinity,
        visible_to_user,
        suggestion,
    })
}

fn report(rig: &mut Rig, mode: &str, hidden: bool) {
    let Some(reading) = measure(rig, mode) else {
        return rig.check(
            &format!("capture ({mode}): a suggestion is on screen"),
            false,
            "no overlay".into(),
        );
    };
    let detail = format!(
        "{:.2}% of the overlay area changed between the capture with the overlay and the capture without it, affinity {:#x}, shown {:?}",
        reading.changed * 100.0,
        reading.affinity,
        reading.suggestion
    );
    rig.check(
        &format!("capture ({mode}): the overlay is visible on this PC"),
        reading.visible_to_user,
        String::new(),
    );
    if hidden {
        rig.check(
            &format!("capture ({mode}): the desktop capture shows no overlay pixels"),
            reading.affinity == WDA_EXCLUDEFROMCAPTURE && reading.changed < HIDDEN_BELOW,
            detail,
        );
    } else {
        rig.check(
            &format!("capture ({mode}): the desktop capture shows the overlay pixels"),
            reading.affinity == WDA_NONE && reading.changed >= SHOWN_ABOVE,
            detail,
        );
    }
}

pub(crate) fn capture_exclusion(rig: &mut Rig) {
    report(rig, "default", true);
    rig.apply(Setting::HideFromCapture(false));
    report(rig, "key off", false);
    rig.apply(Setting::HideFromCapture(true));
    report(rig, "key back on", true);
}

fn settings_window() -> Option<HWND> {
    unsafe { FindWindowW(w!("PithHome"), None).ok() }
}

fn settings_reading(rig: &mut Rig, mode: &str) -> Option<(f64, u32)> {
    rig.command(TrayCommand::Open);
    let started = std::time::Instant::now();
    let hwnd = loop {
        match settings_window().filter(|hwnd| unsafe { IsWindowVisible(*hwnd).as_bool() }) {
            Some(hwnd) => break hwnd,
            None if started.elapsed() > Duration::from_secs(5) => return None,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    std::thread::sleep(Duration::from_millis(900));
    let rect = window_rect(hwnd);
    let (width, height) = (
        (rect.right - rect.left) as usize,
        (rect.bottom - rect.top) as usize,
    );
    let mut affinity = 0u32;
    unsafe {
        let _ = GetWindowDisplayAffinity(hwnd, &mut affinity);
    }
    let shown = capture(rect);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    std::thread::sleep(Duration::from_millis(500));
    let baseline = capture(rect);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    for (name, pixels) in [("shown", &shown), ("gone", &baseline)] {
        let _ = std::fs::write(
            rig.out_dir
                .join(format!("e2e-capture-settings-{mode}-{name}.png")),
            png(width as u32, height as u32, pixels),
        );
    }
    Some((changed_share(&shown, &baseline, width), affinity))
}

fn settings_report(rig: &mut Rig, mode: &str, hidden: bool) {
    let Some((changed, affinity)) = settings_reading(rig, mode) else {
        return rig.check(
            &format!("capture (settings, {mode}): the Settings window opened"),
            false,
            "no window".into(),
        );
    };
    let detail = format!(
        "{:.2}% of the Settings window area changed between the capture with the window and the capture without it, affinity {affinity:#x}",
        changed * 100.0
    );
    if hidden {
        rig.check(
            &format!(
                "capture ({mode}, settings): the desktop capture shows no Settings window pixels"
            ),
            affinity == WDA_EXCLUDEFROMCAPTURE && changed < HIDDEN_BELOW,
            detail,
        );
    } else {
        rig.check(
            &format!("capture ({mode}, settings): the desktop capture shows the Settings window"),
            affinity == WDA_NONE && changed >= SHOWN_ABOVE,
            detail,
        );
    }
}

pub(crate) fn settings_capture_exclusion(rig: &mut Rig) {
    rig.apply(Setting::HideFromCapture(true));
    settings_report(rig, "default", true);
    rig.apply(Setting::HideFromCapture(false));
    settings_report(rig, "key off", false);
    rig.apply(Setting::HideFromCapture(true));
    settings_report(rig, "key back on", true);
    if let Some(hwnd) = settings_window() {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let started = std::time::Instant::now();
        while unsafe { IsWindow(Some(hwnd)).as_bool() }
            && started.elapsed() < Duration::from_secs(3)
        {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    rig.settle(Duration::from_millis(300));
}
