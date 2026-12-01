use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{WM_MOUSEHOVER, WM_MOUSELEAVE};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_CLICK, BM_SETCHECK, BM_SETSTATE, BM_SETSTYLE, IsWindow, SendMessageW, WM_CANCELMODE,
    WM_CAPTURECHANGED, WM_CHANGEUISTATE, WM_ENABLE, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETFOCUS, WM_SETFONT,
    WM_SETREDRAW, WM_SETTEXT, WM_THEMECHANGED, WM_UPDATEUISTATE, WM_WINDOWPOSCHANGED,
};

const DRAWING: [u32; 23] = [
    WM_SETTEXT,
    BM_SETCHECK,
    BM_SETSTATE,
    BM_SETSTYLE,
    BM_CLICK,
    WM_ENABLE,
    WM_SETFOCUS,
    WM_KILLFOCUS,
    WM_LBUTTONDOWN,
    WM_LBUTTONUP,
    WM_LBUTTONDBLCLK,
    WM_KEYDOWN,
    WM_KEYUP,
    WM_CAPTURECHANGED,
    WM_CANCELMODE,
    WM_SETFONT,
    WM_UPDATEUISTATE,
    WM_CHANGEUISTATE,
    WM_MOUSEMOVE,
    WM_MOUSELEAVE,
    WM_MOUSEHOVER,
    WM_THEMECHANGED,
    WM_WINDOWPOSCHANGED,
];

pub static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static QUIET: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

fn draws_itself(message: u32) -> bool {
    DRAWING.contains(&message)
}

pub fn without_native_paint(hwnd: HWND, message: u32, handle: impl FnOnce() -> LRESULT) -> LRESULT {
    let key = hwnd.0 as isize;
    LAST.store(message << 8, std::sync::atomic::Ordering::Relaxed);
    let nested = QUIET.with(|quiet| quiet.borrow().contains(&key));
    if nested || !draws_itself(message) {
        return handle();
    }
    QUIET.with(|quiet| quiet.borrow_mut().push(key));
    LAST.store(message << 8 | 1, std::sync::atomic::Ordering::Relaxed);
    unsafe {
        SendMessageW(hwnd, WM_SETREDRAW, Some(WPARAM(0)), None);
    }
    LAST.store(message << 8 | 2, std::sync::atomic::Ordering::Relaxed);
    let result = handle();
    LAST.store(message << 8 | 3, std::sync::atomic::Ordering::Relaxed);
    QUIET.with(|quiet| quiet.borrow_mut().retain(|held| *held != key));
    if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        unsafe {
            SendMessageW(hwnd, WM_SETREDRAW, Some(WPARAM(1)), None);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
    result
}
