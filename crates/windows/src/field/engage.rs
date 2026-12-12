use std::sync::Mutex;

use pith_core::log;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};

use crate::field::events;
use crate::field::foreground::class_name;
use crate::system::process::window_pid;

const CHROMIUM_CLASS: &str = "Chrome_WidgetWin";
const WEB_CONTENT_CLASS: &str = "Chrome_RenderWidgetHostHWND";
const REMEMBERED: usize = 64;

static AWAKE: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn chromium_pid(window: HWND) -> Option<u32> {
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    if !class_name(root).starts_with(CHROMIUM_CLASS) {
        return None;
    }
    window_pid(root)
}

pub fn may_read(window: HWND) -> bool {
    let Some(pid) = chromium_pid(window) else {
        return true;
    };
    AWAKE.lock().is_ok_and(|awake| awake.contains(&pid))
}

pub fn is_awake(window: HWND) -> bool {
    chromium_pid(window).is_some_and(|pid| AWAKE.lock().is_ok_and(|awake| awake.contains(&pid)))
}

pub fn wake(window: HWND, reason: &str) -> bool {
    let Some(pid) = chromium_pid(window) else {
        return false;
    };
    let Ok(mut awake) = AWAKE.lock() else {
        return false;
    };
    if awake.contains(&pid) {
        return false;
    }
    if awake.len() >= REMEMBERED {
        awake.remove(0);
    }
    awake.push(pid);
    drop(awake);
    log(&format!("chromium process {pid} woken: {reason}"));
    eprintln!("DIAG woken {reason}");
    events::woke();
    true
}

pub fn wake_on_web_event(window: HWND) -> bool {
    class_name(window) == WEB_CONTENT_CLASS && wake(window, "web accessibility event")
}
