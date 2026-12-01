use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DT_EDITCONTROL, DT_NOPREFIX, DT_WORDBREAK, DrawTextW, EndPaint, HFONT,
    InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::EM_GETRECT;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, PRF_CLIENT, PRF_ERASEBKGND, SendMessageW, WM_ERASEBKGND, WM_GETFONT,
    WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT,
};

use super::buffer::Buffer;
use super::metrics::{height, width};
use super::theme::{Rgb, colorref};
use super::window::client_rect;

const SUBCLASS_ID: usize = 0x4F50_4151;
const LINE_BREAK: &str = "\r\n";

struct Hint {
    text: Vec<u16>,
    color: COLORREF,
}

thread_local! {
    static HINTS: RefCell<HashMap<isize, Hint>> = RefCell::new(HashMap::new());
}

fn key(control: HWND) -> isize {
    control.0 as isize
}

pub fn set_hint(control: HWND, text: &str) {
    let text = text.replace('\n', LINE_BREAK).encode_utf16().collect();
    let color = COLORREF::default();
    HINTS.with(|hints| {
        hints
            .borrow_mut()
            .insert(key(control), Hint { text, color })
    });
}

pub fn set_hint_color(control: HWND, color: Rgb) {
    HINTS.with(|hints| {
        if let Some(hint) = hints.borrow_mut().get_mut(&key(control)) {
            hint.color = colorref(color);
        }
    });
}

pub fn refresh(control: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(control), None, false);
    }
}

fn paint_hint(hwnd: HWND, buffer: &Buffer) {
    if unsafe { GetWindowTextLengthW(hwnd) } > 0 {
        return;
    }
    let Some((mut text, color)) = HINTS.with(|hints| {
        hints
            .borrow()
            .get(&key(hwnd))
            .map(|hint| (hint.text.clone(), hint.color))
    }) else {
        return;
    };
    let mut area = RECT::default();
    let font = unsafe {
        SendMessageW(
            hwnd,
            EM_GETRECT,
            None,
            Some(LPARAM(&mut area as *mut RECT as isize)),
        );
        HFONT(SendMessageW(hwnd, WM_GETFONT, None, None).0 as _)
    };
    unsafe {
        let previous = SelectObject(buffer.memory, font.into());
        SetBkMode(buffer.memory, TRANSPARENT);
        SetTextColor(buffer.memory, color);
        DrawTextW(
            buffer.memory,
            &mut text,
            &mut area,
            DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
        );
        SelectObject(buffer.memory, previous);
    }
}

fn paint(hwnd: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut paint) };
    let area = client_rect(hwnd);
    if let Some(buffer) = Buffer::new((width(area), height(area))) {
        unsafe {
            SendMessageW(
                hwnd,
                WM_PRINTCLIENT,
                Some(WPARAM(buffer.memory.0 as usize)),
                Some(LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize)),
            );
        }
        paint_hint(hwnd, &buffer);
        buffer.make_opaque();
        buffer.copy_to(hdc, (0, 0));
    }
    unsafe {
        let _ = EndPaint(hwnd, &paint);
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(hwnd);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCDESTROY => {
            HINTS.with(|hints| hints.borrow_mut().remove(&key(hwnd)));
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
            }
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn make_opaque(control: HWND) {
    unsafe {
        let _ = SetWindowSubclass(control, Some(procedure), SUBCLASS_ID, 0);
    }
}
