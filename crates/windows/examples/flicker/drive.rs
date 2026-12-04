use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::GetUpdateRect;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, DispatchMessageW, EnumChildWindows, GWL_STYLE, GetClassNameW, GetClientRect,
    GetDlgCtrlID, GetWindowLongW, MSG, PM_REMOVE, PeekMessageW, SendMessageW, TranslateMessage,
};
use windows::core::BOOL;

use crate::common::{announced_role, window_title};

const CLASS_CHARS: usize = 64;
const BS_KIND_MASK: u32 = 0xF;
const CHECK_ROLE: i32 = 50002;
const RADIO_ROLE: i32 = 50013;
const BS_OWNERDRAW: u32 = 0xB;
const IDLE: Duration = Duration::from_millis(1);

#[derive(Clone)]
pub struct Child {
    pub hwnd: HWND,
    pub id: i32,
    pub class: String,
    pub style: u32,
    pub title: String,
}

impl Child {
    pub fn is_toggle(&self) -> bool {
        self.class == "Button" && matches!(announced_role(self.hwnd), Some(CHECK_ROLE | RADIO_ROLE))
    }

    pub fn is_hoverable(&self) -> bool {
        self.is_toggle() || (self.class == "Button" && self.style & BS_KIND_MASK == BS_OWNERDRAW)
    }
}

pub fn pump() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

pub fn wait(milliseconds: u64) {
    let until = Instant::now() + Duration::from_millis(milliseconds);
    while Instant::now() < until {
        pump();
        std::thread::sleep(IDLE);
    }
}

unsafe extern "system" fn collect(child: HWND, found: LPARAM) -> BOOL {
    let found = unsafe { &mut *(found.0 as *mut Vec<Child>) };
    let mut name = [0u16; CLASS_CHARS];
    let length = unsafe { GetClassNameW(child, &mut name) } as usize;
    found.push(Child {
        hwnd: child,
        id: unsafe { GetDlgCtrlID(child) },
        class: String::from_utf16_lossy(&name[..length]),
        style: unsafe { GetWindowLongW(child, GWL_STYLE) } as u32,
        title: window_title(child),
    });
    BOOL(1)
}

pub fn children(window: HWND) -> Vec<Child> {
    let mut found: Vec<Child> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM(&mut found as *mut Vec<Child> as isize),
        );
    }
    found
}

pub fn click(control: HWND) {
    unsafe {
        SendMessageW(control, BM_CLICK, Some(WPARAM(0)), Some(LPARAM(0)));
    }
}

pub fn send(control: HWND, message: u32, wparam: usize, lparam: isize) {
    unsafe {
        SendMessageW(control, message, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
    }
}

fn pending_area(hwnd: HWND) -> i64 {
    let mut wanted = RECT::default();
    if unsafe { GetUpdateRect(hwnd, Some(&mut wanted), false) }.as_bool() {
        i64::from(wanted.right - wanted.left) * i64::from(wanted.bottom - wanted.top)
    } else {
        0
    }
}

pub fn pending_share(window: HWND) -> f32 {
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut client);
    }
    let whole = i64::from(client.right - client.left) * i64::from(client.bottom - client.top);
    let pending: i64 = pending_area(window)
        + children(window)
            .iter()
            .map(|child| pending_area(child.hwnd))
            .sum::<i64>();
    pending as f32 / whole.max(1) as f32
}
