use std::time::Duration;

use pith_core::{Setting, TrayCommand};
use pith_windows::KeyAction;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, EnumChildWindows, FindWindowExW, FindWindowW, GetWindowDisplayAffinity,
    GetWindowTextW, IsWindow, IsWindowVisible, PostMessageW, SW_HIDE, SW_SHOW, SendMessageW,
    ShowWindow, WM_CLOSE,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::common::{capture, overlay_visible, overlay_window, png, wide, window_rect};
use crate::harness::fixtures::PROSE;
use crate::harness::rig::Rig;

const LEFT_SKIP_PX: usize = 10;
const CHANNEL_DELTA: i32 = 24;
const HIDDEN_BELOW: f64 = 0.015;
const SHOWN_ABOVE: f64 = 0.03;
const PRIVACY_PAGE: &str = "Privacy && data";
const HIDE_SWITCH: &str = "Hide suggestions from screen sharing and screenshots";
const SWITCH_TAKES_EFFECT: Duration = Duration::from_secs(3);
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

fn press(window: HWND, name: &str) -> bool {
    let text = wide(name);
    let started = std::time::Instant::now();
    while started.elapsed() < SWITCH_TAKES_EFFECT {
        if let Ok(control) =
            unsafe { FindWindowExW(Some(window), None, None, PCWSTR(text.as_ptr())) }
        {
            unsafe {
                SendMessageW(control, BM_CLICK, None, None);
            }
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!(
        "[INFO] controls of the Settings window: {:?}",
        child_titles(window)
    );
    false
}

fn child_titles(window: HWND) -> Vec<String> {
    unsafe extern "system" fn collect(child: HWND, found: LPARAM) -> BOOL {
        let titles = unsafe { &mut *(found.0 as *mut Vec<String>) };
        let mut text = [0u16; 128];
        let length = unsafe { GetWindowTextW(child, &mut text) } as usize;
        titles.push(String::from_utf16_lossy(&text[..length]));
        BOOL(1)
    }
    let mut titles: Vec<String> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM(&mut titles as *mut Vec<String> as isize),
        );
    }
    titles
}

fn affinity_becomes(window: HWND, wanted: u32) -> u32 {
    let started = std::time::Instant::now();
    let mut affinity = u32::MAX;
    while started.elapsed() < SWITCH_TAKES_EFFECT {
        affinity = u32::MAX;
        unsafe {
            let _ = GetWindowDisplayAffinity(window, &mut affinity);
        }
        if affinity == wanted {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    affinity
}

fn real_switch(rig: &mut Rig) {
    rig.command(TrayCommand::Open);
    let started = std::time::Instant::now();
    let window = loop {
        match settings_window().filter(|hwnd| unsafe { IsWindowVisible(*hwnd).as_bool() }) {
            Some(hwnd) => break Some(hwnd),
            None if started.elapsed() > Duration::from_secs(5) => break None,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let Some(window) = window else {
        return rig.check(
            "settings switch: the window opened",
            false,
            "no window".into(),
        );
    };
    let opened = press(window, PRIVACY_PAGE);
    rig.check(
        "settings switch: the Privacy page opened",
        opened,
        String::new(),
    );
    let off = press(window, HIDE_SWITCH);
    let affinity = affinity_becomes(window, WDA_NONE);
    rig.check(
        "turning the switch off inside Settings shows the window to screen capture at once",
        off && affinity == WDA_NONE,
        format!("pressed {off}, affinity {affinity:#x}"),
    );
    let on = press(window, HIDE_SWITCH);
    let affinity = affinity_becomes(window, WDA_EXCLUDEFROMCAPTURE);
    rig.check(
        "turning the switch back on inside Settings hides the window from screen capture at once",
        on && affinity == WDA_EXCLUDEFROMCAPTURE,
        format!("pressed {on}, affinity {affinity:#x}"),
    );
}

pub(crate) fn settings_capture_exclusion(rig: &mut Rig) {
    rig.apply(Setting::HideFromCapture(true));
    settings_report(rig, "default", true);
    rig.apply(Setting::HideFromCapture(false));
    settings_report(rig, "key off", false);
    rig.apply(Setting::HideFromCapture(true));
    settings_report(rig, "key back on", true);
    real_switch(rig);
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
