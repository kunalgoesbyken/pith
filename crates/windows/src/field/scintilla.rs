use pith_core::{Rect, log_once};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Globalization::{CP_UTF8, GetACP, WideCharToMultiByte};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowRect, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETTEXT,
    WM_GETTEXTLENGTH,
};
use windows::core::PCSTR;

use crate::field::caret::gui_thread_info;
use crate::system::monitor::rect_of;

const SCI_GETLENGTH: u32 = 2006;
const SCI_GETCURRENTPOS: u32 = 2008;
const SCI_GETANCHOR: u32 = 2009;
const SCI_GETCODEPAGE: u32 = 2137;
const SCI_SETSEL: u32 = 2160;
const SCI_POINTXFROMPOSITION: u32 = 2164;
const SCI_POINTYFROMPOSITION: u32 = 2165;
const SCI_LINEFROMPOSITION: u32 = 2166;
const SCI_TEXTHEIGHT: u32 = 2279;
const MAX_TEXT_BYTES: usize = 1_000_000;
const CLASS_NAME: &str = "Scintilla";
const MESSAGE_TIMEOUT_MS: u32 = 100;

pub struct Caret {
    pub position: usize,
    pub anchor: usize,
}

pub struct Document {
    text: String,
    codepage: u32,
}

fn class_name(hwnd: HWND) -> Option<String> {
    let mut name = [0u16; 128];
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    (length > 0).then(|| String::from_utf16_lossy(&name[..length as usize]))
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            MESSAGE_TIMEOUT_MS,
            Some(&mut result),
        )
    };
    (sent.0 != 0).then_some(result as isize)
}

fn count(hwnd: HWND, message: u32) -> Option<usize> {
    usize::try_from(send(hwnd, message, 0, 0)?).ok()
}

pub fn focused(root: HWND) -> Option<HWND> {
    let focus = gui_thread_info(Some(root))?.hwndFocus;
    (!focus.is_invalid() && class_name(focus).as_deref() == Some(CLASS_NAME)).then_some(focus)
}

pub fn field_id(hwnd: HWND) -> u64 {
    hwnd.0 as usize as u64
}

pub fn caret(hwnd: HWND) -> Option<Caret> {
    Some(Caret {
        position: count(hwnd, SCI_GETCURRENTPOS)?,
        anchor: count(hwnd, SCI_GETANCHOR)?,
    })
}

pub fn bounds(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .ok()
        .map(|()| rect_of(rect))
}

pub fn caret_rect(hwnd: HWND, position: usize) -> Option<Rect> {
    let position = isize::try_from(position).ok()?;
    let x = i32::try_from(send(hwnd, SCI_POINTXFROMPOSITION, 0, position)?).ok()?;
    let y = i32::try_from(send(hwnd, SCI_POINTYFROMPOSITION, 0, position)?).ok()?;
    let line = usize::try_from(send(hwnd, SCI_LINEFROMPOSITION, position as usize, 0)?).ok()?;
    let height = i32::try_from(send(hwnd, SCI_TEXTHEIGHT, line, 0)?)
        .ok()?
        .max(1);
    let mut point = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut point) }
        .as_bool()
        .then_some(Rect {
            x: point.x,
            y: point.y,
            width: 1,
            height,
        })
}

fn read_text(hwnd: HWND, buffer: &mut [u16]) -> Option<usize> {
    let copied = send(hwnd, WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize)?;
    usize::try_from(copied).ok()
}

fn select_range(hwnd: HWND, anchor: usize, caret: usize) -> Option<()> {
    send(hwnd, SCI_SETSEL, anchor, isize::try_from(caret).ok()?).map(|_| ())
}

fn encoded_length(text: &str, codepage: u32) -> Option<usize> {
    if codepage == CP_UTF8 {
        return Some(text.len());
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Some(0);
    }
    let bytes = unsafe { WideCharToMultiByte(codepage, 0, &wide, None, PCSTR::null(), None) };
    usize::try_from(bytes).ok().filter(|bytes| *bytes > 0)
}

fn character_length(character: char, codepage: u32) -> Option<usize> {
    if character.is_ascii() {
        return Some(1);
    }
    encoded_length(character.encode_utf8(&mut [0u8; 4]), codepage)
}

impl Document {
    pub fn read(hwnd: HWND) -> Option<Self> {
        let bytes = count(hwnd, SCI_GETLENGTH)?;
        if bytes > MAX_TEXT_BYTES {
            log_once("not reading Scintilla: document is larger than the safe text-read limit");
            return None;
        }
        let codepage = match u32::try_from(count(hwnd, SCI_GETCODEPAGE)?).ok()? {
            0 => unsafe { GetACP() },
            codepage => codepage,
        };
        let units = count(hwnd, WM_GETTEXTLENGTH)?;
        if units > bytes {
            return None;
        }
        let mut buffer = vec![0u16; units + 1];
        let copied = read_text(hwnd, &mut buffer)?.min(units);
        let text = String::from_utf16_lossy(&buffer[..copied]);
        if encoded_length(&text, codepage)? != bytes {
            log_once(
                "not reading Scintilla: text encoding did not match the editor's character positions",
            );
            return None;
        }
        Some(Self { text, codepage })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn offset(&self, position: usize) -> Option<usize> {
        if self.codepage == CP_UTF8 {
            return (position <= self.text.len() && self.text.is_char_boundary(position))
                .then_some(position);
        }
        let mut encoded = 0usize;
        for (offset, character) in self.text.char_indices() {
            if encoded == position {
                return Some(offset);
            }
            encoded = encoded.checked_add(character_length(character, self.codepage)?)?;
            if encoded > position {
                return None;
            }
        }
        (encoded == position).then_some(self.text.len())
    }

    fn before_caret(&self, caret: &Caret, word: &str) -> Option<usize> {
        if word.is_empty() {
            return None;
        }
        let offset = self.offset(caret.position)?;
        if !self.text[..offset].ends_with(word) {
            return None;
        }
        caret
            .position
            .checked_sub(encoded_length(word, self.codepage)?)
    }

    fn selected(&self, caret: &Caret) -> Option<&str> {
        let start = self.offset(caret.anchor.min(caret.position))?;
        let end = self.offset(caret.anchor.max(caret.position))?;
        self.text.get(start..end)
    }
}

pub fn select_before_caret(hwnd: HWND, word: &str) -> Option<()> {
    let caret = caret(hwnd)?;
    if caret.position != caret.anchor {
        return None;
    }
    let start = Document::read(hwnd)?.before_caret(&caret, word)?;
    select_range(hwnd, start, caret.position)
}

pub fn collapse_selection(hwnd: HWND, word: &str) -> Option<()> {
    let caret = caret(hwnd)?;
    if caret.position == caret.anchor {
        return None;
    }
    let document = Document::read(hwnd)?;
    if document.selected(&caret)? != word {
        return None;
    }
    select_range(hwnd, caret.position, caret.position)
}
