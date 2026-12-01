use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect, HBRUSH, HDC};
use windows::Win32::UI::WindowsAndMessaging::{GetParent, SendMessageW};

use super::theme::{Rgb, colorref};
use super::window::client_rect;

const HANDLED: LRESULT = LRESULT(1);

thread_local! {
    static BRUSHES: RefCell<HashMap<u32, HBRUSH>> = RefCell::new(HashMap::new());
}

fn brush(color: Rgb) -> HBRUSH {
    BRUSHES.with(|brushes| {
        *brushes
            .borrow_mut()
            .entry(color.0)
            .or_insert_with(|| unsafe { CreateSolidBrush(colorref(color)) })
    })
}

pub fn brush_reply(color: Rgb) -> LRESULT {
    LRESULT(brush(color).0 as isize)
}

pub fn erase(hwnd: HWND, hdc: HDC, color: Rgb) -> LRESULT {
    unsafe {
        FillRect(hdc, &client_rect(hwnd), brush(color));
    }
    HANDLED
}

pub fn erase_as_parent_says(hwnd: HWND, hdc: HDC, ask: u32) -> LRESULT {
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
