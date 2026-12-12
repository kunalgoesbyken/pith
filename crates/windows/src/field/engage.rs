use std::sync::{Mutex, MutexGuard};

use pith_core::log;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};

use crate::field::events;
use crate::field::foreground::class_name;
use crate::system::process::{process_name, window_pid};

const CHROMIUM_CLASS: &str = "Chrome_WidgetWin";
const WEB_CONTENT_CLASS: &str = "Chrome_RenderWidgetHostHWND";
const BROWSERS: [&str; 3] = ["chrome", "msedge", "brave"];
const REMEMBERED: usize = 64;

struct Process {
    pid: u32,
    browser: bool,
    awake: bool,
}

static PROCESSES: Mutex<Vec<Process>> = Mutex::new(Vec::new());

fn entry(processes: &mut MutexGuard<'_, Vec<Process>>, pid: u32) -> usize {
    if let Some(index) = processes.iter().position(|process| process.pid == pid) {
        return index;
    }
    if processes.len() >= REMEMBERED {
        processes.remove(0);
    }
    let browser = process_name(pid).is_some_and(|name| {
        BROWSERS
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    });
    processes.push(Process {
        pid,
        browser,
        awake: false,
    });
    processes.len() - 1
}

fn browser_state(window: HWND) -> Option<(u32, bool)> {
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    if !class_name(root).starts_with(CHROMIUM_CLASS) {
        return None;
    }
    let pid = window_pid(root)?;
    let mut processes = PROCESSES.lock().ok()?;
    let index = entry(&mut processes, pid);
    let process = &processes[index];
    process.browser.then_some((pid, process.awake))
}

pub fn may_read(window: HWND) -> bool {
    browser_state(window).is_none_or(|(_, awake)| awake)
}

pub fn is_awake(window: HWND) -> bool {
    browser_state(window).is_some_and(|(_, awake)| awake)
}

pub fn wake(window: HWND, reason: &str) -> bool {
    let Some((pid, false)) = browser_state(window) else {
        return false;
    };
    let Ok(mut processes) = PROCESSES.lock() else {
        return false;
    };
    let index = entry(&mut processes, pid);
    processes[index].awake = true;
    drop(processes);
    log(&format!("browser process {pid} woken: {reason}"));
    events::woke();
    true
}

pub fn wake_on_web_event(window: HWND) -> bool {
    class_name(window) == WEB_CONTENT_CLASS && wake(window, "web accessibility event")
}
