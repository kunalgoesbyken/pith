use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MapWindowPoints, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, HCURSOR, IDC_ARROW, LoadCursorW, RegisterClassW, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WNDCLASSW, WNDPROC,
};
use windows::core::PCWSTR;

use super::metrics::{BASE_DPI, Scale, height, width};

pub const SCREEN_SHARE_PERCENT: i32 = 90;
const WHEEL_STEP: i32 = 120;
const PAGE_STEP: i32 = 96;

pub fn wheel_to_pixels(scale: Scale, wheel: i32) -> i32 {
    -wheel * scale.px(PAGE_STEP) / WHEEL_STEP
}

pub fn reveal_in(window: HWND, control: HWND, margin: i32) -> Option<i32> {
    let mut bounds = RECT::default();
    unsafe {
        let _ = GetWindowRect(control, &mut bounds);
        let corners = std::slice::from_raw_parts_mut(&mut bounds as *mut RECT as *mut POINT, 2);
        MapWindowPoints(None, Some(window), corners);
    }
    let area = client_rect(window);
    if bounds.top < margin {
        Some(bounds.top - margin)
    } else if bounds.bottom > area.bottom - margin {
        Some(bounds.bottom - area.bottom + margin)
    } else {
        None
    }
}

pub fn instance() -> windows::core::Result<HINSTANCE> {
    unsafe { GetModuleHandleW(None) }.map(Into::into)
}

pub fn client_rect(window: HWND) -> RECT {
    let mut area = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut area);
    }
    area
}

pub fn work_area(window: HWND) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcWork)
}

pub fn arrow_cursor() -> windows::core::Result<HCURSOR> {
    unsafe { LoadCursorW(None, IDC_ARROW) }
}

pub fn window_class(procedure: WNDPROC, instance: HINSTANCE, name: PCWSTR) -> WNDCLASSW {
    WNDCLASSW {
        lpfnWndProc: procedure,
        hInstance: instance,
        lpszClassName: name,
        ..Default::default()
    }
}

pub fn register_class(class: &WNDCLASSW) {
    unsafe {
        RegisterClassW(class);
    }
}

pub fn dpi_scale(wparam: WPARAM) -> Scale {
    Scale(((wparam.0 & 0xFFFF) as u32).max(BASE_DPI))
}

fn suggested_rect(lparam: LPARAM) -> RECT {
    unsafe { *(lparam.0 as *const RECT) }
}

pub fn follow_suggested_position(window: HWND, lparam: LPARAM) {
    let suggested = suggested_rect(lparam);
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            suggested.left,
            suggested.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn follow_suggested_rect(window: HWND, lparam: LPARAM) {
    let suggested = suggested_rect(lparam);
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            suggested.left,
            suggested.top,
            width(suggested),
            height(suggested),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(test)]
pub fn one_window_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static WINDOWS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WINDOWS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
