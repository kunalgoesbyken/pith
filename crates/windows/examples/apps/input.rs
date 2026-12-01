use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
    SendInput, VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, IsWindowVisible, SW_MAXIMIZE, SetCursorPos, SetForegroundWindow, ShowWindow,
};
use windows::core::BOOL;

use crate::common::{window_rect, window_title};

const KEY_GAP: Duration = Duration::from_millis(30);
const HUMAN_GAP_MS: u64 = 80;
const HUMAN_JITTER_MS: u64 = 35;
const HUMAN_WORD_PAUSE_MS: u64 = 55;
const JITTER_MULTIPLIER: u64 = 6364136223846793005;
const JITTER_INCREMENT: u64 = 1442695040888963407;
const JITTER_SHIFT: u32 = 33;
const WINDOW_WAIT: Duration = Duration::from_secs(25);
const GONE_WAIT: Duration = Duration::from_secs(40);
const WINDOW_SETTLE: Duration = Duration::from_millis(2000);
const CLOSE_SETTLE: Duration = Duration::from_millis(1500);
pub const POLL: Duration = Duration::from_millis(250);

fn keyboard(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn inject(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn press(vk: VIRTUAL_KEY) {
    inject(&[
        keyboard(vk, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(vk, 0, KEYEVENTF_KEYUP),
    ]);
}

pub fn type_text(text: &str) {
    for unit in text.encode_utf16() {
        inject(&[
            keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
        std::thread::sleep(KEY_GAP);
    }
}

pub fn chord(modifier: VIRTUAL_KEY, vk: VIRTUAL_KEY) {
    inject(&[
        keyboard(modifier, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(vk, 0, KEYBD_EVENT_FLAGS(0)),
        keyboard(vk, 0, KEYEVENTF_KEYUP),
        keyboard(modifier, 0, KEYEVENTF_KEYUP),
    ]);
}

pub struct Pace(u64);

impl Pace {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_gap(&mut self, unit: u16) -> Duration {
        self.0 = self
            .0
            .wrapping_mul(JITTER_MULTIPLIER)
            .wrapping_add(JITTER_INCREMENT);
        let jitter = (self.0 >> JITTER_SHIFT) % (HUMAN_JITTER_MS + 1);
        let pause = if unit == u16::from(b' ') {
            HUMAN_WORD_PAUSE_MS
        } else {
            0
        };
        Duration::from_millis(HUMAN_GAP_MS + jitter + pause)
    }
}

pub fn type_human(text: &str, pace: &mut Pace) {
    for unit in text.encode_utf16() {
        inject(&[
            keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
        std::thread::sleep(pace.next_gap(unit));
    }
}

pub fn click_center(hwnd: HWND) {
    let rect = window_rect(hwnd);
    click((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
}

pub fn raise(hwnd: HWND) {
    press(VK_MENU);
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

fn click(x: i32, y: i32) {
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    inject(&[mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)]);
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<(HWND, String)>) };
    if unsafe { IsWindowVisible(hwnd).as_bool() } {
        let title = window_title(hwnd);
        if !title.is_empty() {
            found.push((hwnd, title));
        }
    }
    BOOL(1)
}

fn visible_windows() -> Vec<(HWND, String)> {
    let mut found: Vec<(HWND, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM(&mut found as *mut Vec<(HWND, String)> as isize),
        );
    }
    found
}

pub fn visible_titles() -> String {
    let titles: Vec<String> = visible_windows()
        .into_iter()
        .map(|(_, title)| title)
        .collect();
    format!("windows {titles:?}")
}

fn find_window(marker: &str) -> Option<HWND> {
    visible_windows()
        .into_iter()
        .find(|(_, title)| title.contains(marker))
        .map(|(hwnd, _)| hwnd)
}

pub fn wait_for_window(marker: &str) -> Option<HWND> {
    let deadline = Instant::now() + WINDOW_WAIT;
    while Instant::now() < deadline {
        if let Some(hwnd) = find_window(marker) {
            return Some(hwnd);
        }
        std::thread::sleep(POLL);
    }
    None
}

pub fn wait_until_gone(marker: &str) {
    let deadline = Instant::now() + GONE_WAIT;
    while find_window(marker).is_some() && Instant::now() < deadline {
        std::thread::sleep(POLL);
    }
    std::thread::sleep(CLOSE_SETTLE);
}

pub fn focus_field(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
    }
    raise(hwnd);
    std::thread::sleep(WINDOW_SETTLE);
    click_center(hwnd);
}
