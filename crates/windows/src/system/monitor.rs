use pith_core::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

use crate::ui::BASE_DPI;

pub fn rect_of(raw: RECT) -> Rect {
    Rect {
        x: raw.left,
        y: raw.top,
        width: raw.right - raw.left,
        height: raw.bottom - raw.top,
    }
}

unsafe extern "system" fn collect_work_area(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        unsafe { &mut *(data.0 as *mut Vec<Rect>) }.push(rect_of(info.rcWork));
    }
    BOOL(1)
}

pub fn work_areas() -> Vec<Rect> {
    let mut areas: Vec<Rect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_work_area),
            LPARAM(&mut areas as *mut Vec<Rect> as isize),
        );
    }
    areas
}

pub fn monitor_dpi(caret: Option<&Rect>, window: HWND) -> u32 {
    let monitor = unsafe {
        match caret {
            Some(caret) => MonitorFromPoint(
                POINT {
                    x: caret.x,
                    y: caret.y + caret.height / 2,
                },
                MONITOR_DEFAULTTONEAREST,
            ),
            None => MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
        }
    };
    dpi_of(monitor)
}

pub fn dpi_of(monitor: HMONITOR) -> u32 {
    let (mut x, mut y) = (0, 0);
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) }
        .map_or(BASE_DPI, |_| x)
        .max(BASE_DPI)
}
