use std::time::Duration;

use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;

fn read_clipboard_text() -> Option<String> {
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).ok()?;
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let global = windows::Win32::Foundation::HGLOBAL(handle.0);
        let pointer = GlobalLock(global) as *const u16;
        if pointer.is_null() {
            return None;
        }
        let mut length = 0;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
        let _ = GlobalUnlock(global);
        Some(text)
    }
}

pub(crate) fn clipboard_text() -> Option<String> {
    for _ in 0..50 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            let text = read_clipboard_text();
            let _ = unsafe { CloseClipboard() };
            return text;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

pub(crate) fn set_clipboard_text(text: &str) -> bool {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};

    for _ in 0..50 {
        if unsafe { OpenClipboard(None) }.is_err() {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let stored = unsafe {
            let _ = EmptyClipboard();
            GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).is_ok_and(|global: HGLOBAL| {
                let pointer = GlobalLock(global) as *mut u16;
                std::ptr::copy_nonoverlapping(units.as_ptr(), pointer, units.len());
                let _ = GlobalUnlock(global);
                SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(global.0))).is_ok()
            })
        };
        let _ = unsafe { CloseClipboard() };
        return stored;
    }
    false
}
