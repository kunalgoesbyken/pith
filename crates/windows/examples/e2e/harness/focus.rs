use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput,
    VIRTUAL_KEY, VK_MENU,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, PostMessageW, SetCursorPos, SetForegroundWindow,
};

use crate::common::window_rect;
use crate::harness::window::{BUSY, Field};

const SETTLE: Duration = Duration::from_millis(350);

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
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

pub(crate) fn hold(vk: VIRTUAL_KEY) {
    inject(&[key(vk, false)]);
}

pub(crate) fn release(vk: VIRTUAL_KEY) {
    inject(&[key(vk, true)]);
}

pub(crate) fn chord(keys: &[VIRTUAL_KEY]) {
    let down: Vec<INPUT> = keys.iter().map(|vk| key(*vk, false)).collect();
    let up: Vec<INPUT> = keys.iter().rev().map(|vk| key(*vk, true)).collect();
    inject(&down);
    inject(&up);
}

pub(crate) fn focus(field: Field) -> bool {
    let host = HWND(field.host as _);
    unsafe {
        inject(&[key(VK_MENU, false), key(VK_MENU, true)]);
        let _ = SetForegroundWindow(host);
    }
    std::thread::sleep(SETTLE);
    let rect = window_rect(host);
    unsafe {
        let _ = SetCursorPos((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
    }
    inject(&[mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)]);
    std::thread::sleep(SETTLE);
    unsafe { GetForegroundWindow() == host }
}

pub(crate) fn stall(field: Field, milliseconds: u64) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(field.host as _)),
            BUSY,
            WPARAM(milliseconds as usize),
            LPARAM(0),
        );
    }
}
