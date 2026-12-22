use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::host::appearance::is_appearance_change;
use crate::host::process::window_pid;
use crate::host::single::wait_for_instance;
use crate::host::wide::wide;
use crate::ui;

const REVEAL_ATTEMPTS: u32 = 50;
const REVEAL_RETRY: Duration = Duration::from_millis(100);
const CONTROL_CLASS: PCWSTR = w!("PithControl");
const CONTROL_TITLE: &str = "pith-control";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE_CHARS: usize = 64;
const SWITCH_WAIT: Duration = Duration::from_secs(20);
const WM_WAKE: u32 = WM_APP + 1;
const SESSION_ENDS: [u32; 4] = [
    WTS_SESSION_LOCK,
    WTS_CONSOLE_DISCONNECT,
    WTS_REMOTE_DISCONNECT,
    WTS_SESSION_LOGOFF,
];

fn reveal_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("PithReveal")) })
}

fn quit_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("PithQuit")) })
}

fn running_version(control: HWND) -> Option<String> {
    let mut title = [0u16; TITLE_CHARS];
    let length = usize::try_from(unsafe { GetWindowTextW(control, &mut title) }).ok()?;
    let title = String::from_utf16_lossy(&title[..length]);
    let version = title.strip_prefix(CONTROL_TITLE)?.trim();
    Some(version.to_string())
}

fn running_control() -> Option<HWND> {
    for _ in 0..REVEAL_ATTEMPTS {
        if let Ok(control) = unsafe { FindWindowW(CONTROL_CLASS, None) } {
            return Some(control);
        }
        std::thread::sleep(REVEAL_RETRY);
    }
    None
}

pub fn reveal_running_instance() {
    let Some(control) = running_control() else {
        return;
    };
    let Some(pid) = window_pid(control) else {
        return;
    };
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(control), reveal_message(), WPARAM(0), LPARAM(0));
    }
}

fn ask(text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text = wide(text);
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Pith"), flags) }
}

pub fn hand_over(instance: &str) -> bool {
    let Some(control) = running_control() else {
        return false;
    };
    let running = running_version(control).filter(|version| !version.is_empty());
    if running.as_deref() == Some(VERSION) {
        reveal_running_instance();
        return false;
    }
    let (named, other) = match &running {
        Some(version) => (format!("Pith {version}"), format!("Pith {version}")),
        None => ("An older Pith".to_string(), "the older Pith".to_string()),
    };
    let question = format!(
        "{named} is already running in the tray, and this is Pith {VERSION}.\n\nQuit {other} and start Pith {VERSION}?"
    );
    if ask(&question, MB_YESNO | MB_ICONQUESTION) != IDYES {
        reveal_running_instance();
        return false;
    }
    let Some(pid) = window_pid(control) else {
        return false;
    };
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(control), quit_message(), WPARAM(0), LPARAM(0));
    }
    if wait_for_instance(instance, SWITCH_WAIT) {
        return true;
    }
    ask(
        &format!(
            "{named} did not quit. Quit it from the tray menu, then start Pith {VERSION} again."
        ),
        MB_OK | MB_ICONWARNING,
    );
    false
}

#[derive(Clone, Default)]
pub struct Waker(Arc<AtomicIsize>);

impl Waker {
    pub fn wake(&self) {
        let hwnd = self.0.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn attach(&self, hwnd: HWND) {
        self.0.store(hwnd.0 as isize, Ordering::SeqCst);
    }
}

type SessionEnd = Rc<dyn Fn() -> bool>;

pub enum Signal {
    Wake,
    SessionEnd,
    Timer(usize),
    Hotkey(i32),
    Power,
    Locked,
    Appearance,
    Reveal,
    Quit,
}

thread_local! {
    static SIGNALS: RefCell<VecDeque<Signal>> = const { RefCell::new(VecDeque::new()) };
    static ENDING: RefCell<Option<SessionEnd>> = const { RefCell::new(None) };
}

pub struct SessionGuard;

impl Drop for SessionGuard {
    fn drop(&mut self) {
        ENDING.with(|hook| hook.replace(None));
    }
}

pub fn arm_session_end(handler: impl Fn() -> bool + 'static) -> SessionGuard {
    ENDING.with(|hook| hook.replace(Some(Rc::new(handler))));
    SessionGuard
}

fn end_session() {
    let handler = ENDING.with(|hook| hook.borrow().clone());
    if !handler.is_some_and(|handler| handler()) {
        SIGNALS.with(|queue| queue.borrow_mut().push_back(Signal::SessionEnd));
    }
}

unsafe extern "system" fn control_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                end_session();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    let signal = match message {
        _ if message == reveal_message() => Some(Signal::Reveal),
        _ if message == quit_message() => Some(Signal::Quit),
        WM_WAKE => Some(Signal::Wake),
        WM_TIMER => Some(Signal::Timer(wparam.0)),
        WM_HOTKEY => Some(Signal::Hotkey(wparam.0 as i32)),
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => Some(Signal::Power),
        WM_WTSSESSION_CHANGE if SESSION_ENDS.contains(&(wparam.0 as u32)) => Some(Signal::Locked),
        _ if is_appearance_change(message, wparam, lparam) => Some(Signal::Appearance),
        _ => None,
    };
    if let Some(signal) = signal {
        let handled = LRESULT(isize::from(matches!(signal, Signal::Power)));
        SIGNALS.with(|queue| queue.borrow_mut().push_back(signal));
        return handled;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

pub fn control_window() -> windows::core::Result<HWND> {
    unsafe {
        let instance = ui::instance()?;
        ui::register_class(&ui::window_class(
            Some(control_procedure),
            instance,
            CONTROL_CLASS,
        ));
        let title = wide(&format!("{CONTROL_TITLE} {VERSION}"));
        let control = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CONTROL_CLASS,
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        if let Err(error) = WTSRegisterSessionNotification(control, NOTIFY_FOR_THIS_SESSION) {
            pith_core::log(&format!("lock notices unavailable: {error}"));
        }
        Ok(control)
    }
}

pub fn next_signal() -> Option<Signal> {
    SIGNALS.with(|queue| queue.borrow_mut().pop_front())
}
