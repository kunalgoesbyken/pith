use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::RichEdit::{
    CFM_COLOR, CHARFORMAT2W, CHARFORMATW, EM_EXLIMITTEXT, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT,
    EM_SETEVENTMASK, EM_SETTEXTMODE, ENM_CHANGE, SCF_ALL, SCF_DEFAULT, TM_PLAINTEXT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW, WM_SETFONT, WS_TABSTOP,
};
use windows::core::w;

use super::control::Parent;
use super::font::gdi_font;
use super::metrics::{Role, Scale};
use super::opaque::{make_opaque, set_hint, style_hint};
use super::theme::{Theme, colorref};

const BOX_STYLE: u32 = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_TABSTOP.0;
const LINE_STYLE: u32 = ES_AUTOHSCROLL as u32 | WS_TABSTOP.0;
const MAX_CHARS: usize = 20_000;

thread_local! {
    static FONT: RefCell<Option<(u32, HFONT)>> = const { RefCell::new(None) };
}

fn font_for(scale: Scale) -> Option<HFONT> {
    FONT.with(|cell| {
        let mut cached = cell.borrow_mut();
        if let Some((dpi, font)) = *cached
            && dpi == scale.0
        {
            return Some(font);
        }
        let font = gdi_font(Role::Body, scale)?;
        if let Some((_, old)) = cached.replace((scale.0, font)) {
            unsafe {
                let _ = DeleteObject(old.into());
            }
        }
        Some(font)
    })
}

pub fn create(
    parent: &Parent,
    id: i32,
    bounds: windows::Win32::Foundation::RECT,
    (single_line, hint): (bool, Option<&str>),
) -> windows::core::Result<HWND> {
    unsafe {
        let _ = LoadLibraryW(w!("Msftedit.dll"));
    }
    let style = if single_line { LINE_STYLE } else { BOX_STYLE };
    let edit = parent.child(w!("RICHEDIT50W"), "", style, id, bounds)?;
    make_opaque(edit);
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
