use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DT_EDITCONTROL, DT_NOPREFIX, DT_WORDBREAK, DrawTextW, EndPaint, HDC, HFONT, InvalidateRect,
    PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::EM_GETRECT;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, PRF_CLIENT, PRF_ERASEBKGND, SendMessageW, WM_CTLCOLOREDIT, WM_ERASEBKGND,
    WM_NCDESTROY, WM_PAINT, WM_PRINTCLIENT,
};

use super::backdrop::{begin_paint, erase_as_parent_says};
use super::buffer::Buffer;
use super::metrics::{height, width};
use super::theme::{Rgb, colorref};
use super::window::client_rect;

const SUBCLASS_ID: usize = 0x4F50_4151;
const LINE_BREAK: &str = "\r\n";

struct Hint {
    text: Vec<u16>,
    color: COLORREF,
    font: HFONT,
}

thread_local! {
    static HINTS: RefCell<HashMap<isize, Hint>> = RefCell::new(HashMap::new());
}

fn key(control: HWND) -> isize {
    control.0 as isize
}

pub fn set_hint(control: HWND, text: &str) {
    let text = text.replace('\n', LINE_BREAK).encode_utf16().collect();
    let hint = Hint {
        text,
        color: COLORREF::default(),
        font: HFONT::default(),
    };
    HINTS.with(|hints| hints.borrow_mut().insert(key(control), hint));
}

pub fn style_hint(control: HWND, color: Rgb, font: HFONT) {
    HINTS.with(|hints| {
        if let Some(hint) = hints.borrow_mut().get_mut(&key(control)) {
            hint.color = colorref(color);
            hint.font = font;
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
    let Some((mut text, color, font)) = HINTS.with(|hints| {
        hints
            .borrow()
            .get(&key(hwnd))
            .map(|hint| (hint.text.clone(), hint.color, hint.font))
    }) else {
        return;
    };
    let mut area = RECT::default();
    unsafe {
        SendMessageW(
            hwnd,
            EM_GETRECT,
            None,
            Some(LPARAM(&mut area as *mut RECT as isize)),
        );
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

fn print(hwnd: HWND, hdc: HDC) {
    let area = client_rect(hwnd);
    if let Some(buffer) = Buffer::new((width(area), height(area))) {
        unsafe {
            DefSubclassProc(
                hwnd,
                WM_PRINTCLIENT,
                WPARAM(buffer.memory.0 as usize),
                LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize),
            );
        }
        paint_hint(hwnd, &buffer);
        buffer.make_opaque();
        buffer.copy_to(hdc, (0, 0));
    } else {
        erase_as_parent_says(hwnd, hdc, WM_CTLCOLOREDIT);
    }
}

fn paint(hwnd: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let hdc = begin_paint(hwnd, &mut paint);
    print(hwnd, hdc);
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
        WM_PRINTCLIENT => {
            print(hwnd, HDC(wparam.0 as _));
            return LRESULT(0);
        }
        WM_ERASEBKGND => return erase_as_parent_says(hwnd, HDC(wparam.0 as _), WM_CTLCOLOREDIT),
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
