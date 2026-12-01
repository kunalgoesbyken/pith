use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, FillRect, HBRUSH, HDC, PAINTSTRUCT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetParent, SendMessageW, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT,
};

use super::theme::{Rgb, colorref};
use super::window::client_rect;

const HANDLED: LRESULT = LRESULT(1);
const SUBCLASS_ID: usize = 0x4241_434B;

thread_local! {
    static BRUSHES: RefCell<HashMap<u32, HBRUSH>> = RefCell::new(HashMap::new());
    static PAINTING: Cell<bool> = const { Cell::new(false) };
}

pub fn while_painting<R>(paint: impl FnOnce() -> R) -> R {
    let before = PAINTING.replace(true);
    let result = paint();
    PAINTING.set(before);
    result
}

pub fn painting() -> bool {
    PAINTING.get()
}

pub fn begin_paint(hwnd: HWND, paint: &mut PAINTSTRUCT) -> HDC {
    while_painting(|| unsafe { BeginPaint(hwnd, paint) })
}

fn brush(color: Rgb) -> HBRUSH {
    BRUSHES.with(|brushes| {
        *brushes
            .borrow_mut()
            .entry(color.0)
            .or_insert_with(|| unsafe { CreateSolidBrush(colorref(color)) })
    })
}

pub fn fill(hdc: HDC, area: RECT, color: Rgb) {
    unsafe {
        FillRect(hdc, &area, brush(color));
    }
}

pub fn brush_reply(color: Rgb) -> LRESULT {
    LRESULT(brush(color).0 as isize)
}

pub fn erase(hwnd: HWND, hdc: HDC, color: Rgb) -> LRESULT {
    if PAINTING.get() {
        return HANDLED;
    }
    unsafe {
        FillRect(hdc, &client_rect(hwnd), brush(color));
    }
    HANDLED
}

pub fn erase_as_parent_says(hwnd: HWND, hdc: HDC, ask: u32) -> LRESULT {
    if PAINTING.get() {
        return HANDLED;
    }
    let Ok(parent) = (unsafe { GetParent(hwnd) }) else {
        return HANDLED;
    };
    let reply = unsafe {
        SendMessageW(
            parent,
            ask,
            Some(WPARAM(hdc.0 as usize)),
            Some(LPARAM(hwnd.0 as isize)),
        )
    };
    if reply.0 != 0 {
        unsafe {
            FillRect(hdc, &client_rect(hwnd), HBRUSH(reply.0 as _));
        }
    }
    HANDLED
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    ask: usize,
) -> LRESULT {
    match message {
        WM_ERASEBKGND => return erase_as_parent_says(hwnd, HDC(wparam.0 as _), ask as u32),
        WM_PAINT => {
            return while_painting(|| unsafe { DefSubclassProc(hwnd, message, wparam, lparam) });
        }
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn erase_like_parent(hwnd: HWND, ask: u32) {
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID, ask as usize);
    }
}
