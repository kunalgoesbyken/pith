use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HFONT;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::Controls::RichEdit::{
    CFM_COLOR, CHARFORMAT2W, CHARFORMATW, EM_EXLIMITTEXT, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT,
    EM_SETEVENTMASK, EM_SETTEXTMODE, ENM_CHANGE, SCF_ALL, SCF_DEFAULT, TM_PLAINTEXT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetParent, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SETFONT,
    WS_TABSTOP,
};
use windows::core::w;

use super::canvas::Canvas;
use super::control::Parent;
use super::font::gdi_font;
use super::metrics::{FOCUS_RING, RADIUS_CONTROL, Role, STROKE, Scale, rect, width};
use super::opaque::{make_opaque, set_hint, style_hint};
use super::shape::Corner;
use super::theme::{Theme, colorref};

const BOX_STYLE: u32 = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_TABSTOP.0;
const LINE_STYLE: u32 = ES_AUTOHSCROLL as u32 | WS_TABSTOP.0;
const MAX_CHARS: usize = 20_000;
const SUBCLASS_ID: usize = 0x5748_4C53;
static RICH_EDIT: Once = Once::new();

thread_local! {
    static FONTS: RefCell<HashMap<u32, HFONT>> = RefCell::new(HashMap::new());
}

pub fn paint_frame(canvas: &Canvas, theme: &Theme, scale: Scale, bounds: RECT, focused: bool) {
    let palette = &theme.palette;
    let shape = canvas.shape(bounds, Corner::Control);
    canvas.fill_shape(shape, palette.field);
    canvas.stroke_shape(shape, palette.stroke_strong, scale.px(STROKE));
    if !focused {
        return;
    }
    let thickness = scale.px(FOCUS_RING);
    let reach = scale.px(RADIUS_CONTROL);
    canvas.fill(
        rect(
            bounds.left + reach,
            bounds.bottom - thickness,
            width(bounds) - 2 * reach,
            thickness,
        ),
        palette.accent.base,
    );
}

fn font_for(scale: Scale) -> Option<HFONT> {
    FONTS.with(|cell| {
        let mut cached = cell.borrow_mut();
        if let Some(font) = cached.get(&scale.0) {
            return Some(*font);
        }
        let font = gdi_font(Role::Body, scale)?;
        cached.insert(scale.0, font);
        Some(font)
    })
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
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if let Ok(parent) = unsafe { GetParent(hwnd) } {
                return unsafe { SendMessageW(parent, message, Some(wparam), Some(lparam)) };
            }
        }
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS_ID);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

pub fn create(
    parent: &Parent,
    id: i32,
    bounds: windows::Win32::Foundation::RECT,
    (single_line, hint): (bool, Option<&str>),
) -> windows::core::Result<HWND> {
    RICH_EDIT.call_once(|| unsafe {
        let _ = LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32);
    });
    let style = if single_line { LINE_STYLE } else { BOX_STYLE };
    let edit = parent.child(w!("RICHEDIT50W"), "", style, id, bounds)?;
    make_opaque(edit);
    unsafe {
        let _ = SetWindowSubclass(edit, Some(procedure), SUBCLASS_ID, 0);
    }
    if let Some(hint) = hint {
        set_hint(edit, hint);
    }
    unsafe {
        SendMessageW(
            edit,
            EM_SETTEXTMODE,
            Some(WPARAM(TM_PLAINTEXT.0 as usize)),
            None,
        );
        SendMessageW(
            edit,
            EM_EXLIMITTEXT,
            Some(WPARAM(0)),
            Some(LPARAM(MAX_CHARS as isize)),
        );
        SendMessageW(
            edit,
            EM_SETEVENTMASK,
            Some(WPARAM(0)),
            Some(LPARAM(ENM_CHANGE as isize)),
        );
    }
    Ok(edit)
}

pub fn style(edit: HWND, theme: &Theme, scale: Scale) {
    let palette = &theme.palette;
    let format = CHARFORMAT2W {
        Base: CHARFORMATW {
            cbSize: size_of::<CHARFORMAT2W>() as u32,
            dwMask: CFM_COLOR,
            crTextColor: colorref(palette.text),
            ..Default::default()
        },
        ..Default::default()
    };
    let font = font_for(scale);
    if let Some(font) = font {
        style_hint(edit, palette.text_tertiary, font);
    }
    unsafe {
        if let Some(font) = font {
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
        SendMessageW(
            edit,
            EM_SETBKGNDCOLOR,
            Some(WPARAM(0)),
            Some(LPARAM(colorref(palette.field).0 as isize)),
        );
        for scope in [SCF_DEFAULT, SCF_ALL] {
            SendMessageW(
                edit,
                EM_SETCHARFORMAT,
                Some(WPARAM(scope as usize)),
                Some(LPARAM(&format as *const CHARFORMAT2W as isize)),
            );
        }
    }
}

pub use super::opaque::refresh;

pub fn text(edit: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(edit) }.max(0) as usize;
    let mut buffer = vec![0u16; length + 1];
    let copied = unsafe { GetWindowTextW(edit, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied])
}
