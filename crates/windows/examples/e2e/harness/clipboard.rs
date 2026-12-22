use std::time::{Duration, Instant};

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

fn private_format(name: &str) -> u32 {
    let name = crate::common::wide(name);
    unsafe {
        windows::Win32::System::DataExchange::RegisterClipboardFormatW(windows::core::PCWSTR(
            name.as_ptr(),
        ))
    }
}

fn open_clipboard() -> bool {
    for _ in 0..50 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn store(format: u32, bytes: &[u8]) {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::SetClipboardData;
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};

    unsafe {
        if let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) {
            let global: HGLOBAL = global;
            let pointer = GlobalLock(global) as *mut u8;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
            let _ = GlobalUnlock(global);
            let _ = SetClipboardData(format, Some(HANDLE(global.0)));
        }
    }
}

pub(crate) fn set_clipboard_with(text: &str, name: &str, bytes: &[u8]) -> bool {
    use windows::Win32::System::DataExchange::EmptyClipboard;

    if !open_clipboard() {
        return false;
    }
    unsafe {
        let _ = EmptyClipboard();
    }
    let units: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    store(CF_UNICODETEXT.0 as u32, &units);
    store(private_format(name), bytes);
    let _ = unsafe { CloseClipboard() };
    true
}

pub(crate) fn clipboard_bytes(name: &str) -> Option<Vec<u8>> {
    if !open_clipboard() {
        return None;
    }
    let format = private_format(name);
    let bytes = unsafe {
        GetClipboardData(format).ok().and_then(|handle| {
            let global = windows::Win32::Foundation::HGLOBAL(handle.0);
            let pointer = GlobalLock(global) as *const u8;
            if pointer.is_null() {
                return None;
            }
            let size = windows::Win32::System::Memory::GlobalSize(global);
            let bytes = std::slice::from_raw_parts(pointer, size).to_vec();
            let _ = GlobalUnlock(global);
            Some(bytes)
        })
    };
    let _ = unsafe { CloseClipboard() };
    bytes
}

pub(crate) fn set_clipboard_object() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Gdi::CreateBitmap;
    use windows::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};

    if !open_clipboard() {
        return false;
    }
    let stored = unsafe {
        let _ = EmptyClipboard();
        let bitmap = CreateBitmap(1, 1, 1, 1, None);
        SetClipboardData(GDI_OBJECT_FORMAT, Some(HANDLE(bitmap.0))).is_ok()
    };
    let _ = unsafe { CloseClipboard() };
    stored
}

pub(crate) fn set_clipboard_unrenderable(owner: isize, text: &str, name: &str) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};

    for _ in 0..50 {
        if unsafe { OpenClipboard(Some(HWND(owner as _))) }.is_err() {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let units: Vec<u8> = text
            .encode_utf16()
            .chain(Some(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        let stored = unsafe {
            let _ = EmptyClipboard();
            store(CF_UNICODETEXT.0 as u32, &units);
            SetClipboardData(private_format(name), None).is_ok()
        };
        let _ = unsafe { CloseClipboard() };
        return stored;
    }
    false
}

pub(crate) fn format_present(name: &str) -> bool {
    unsafe { IsClipboardFormatAvailable(private_format(name)).is_ok() }
}

pub(crate) fn object_format_present() -> bool {
    unsafe { IsClipboardFormatAvailable(GDI_OBJECT_FORMAT).is_ok() }
}

const GDI_OBJECT_FORMAT: u32 = 0x300;

pub(crate) fn empty_while_held(
    hold: Duration,
    text: &str,
    once_open: impl FnOnce(),
) -> Option<Duration> {
    use windows::Win32::System::DataExchange::EmptyClipboard;

    if !open_clipboard() {
        return None;
    }
    once_open();
    std::thread::sleep(hold);
    println!("[INFO] clipboard owner before emptying: {}", owner_class());
    let started = Instant::now();
    unsafe {
        let _ = EmptyClipboard();
    }
    let took = started.elapsed();
    let units: Vec<u8> = text
        .encode_utf16()
        .chain(Some(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    store(CF_UNICODETEXT.0 as u32, &units);
    let _ = unsafe { CloseClipboard() };
    Some(took)
}

fn owner_class() -> String {
    use windows::Win32::System::DataExchange::GetClipboardOwner;
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let Ok(owner) = (unsafe { GetClipboardOwner() }) else {
        return "none".into();
    };
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(owner, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}
