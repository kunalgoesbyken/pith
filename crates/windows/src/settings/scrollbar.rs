use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_CANCELMODE, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};

use super::model::{Effect, read, update};
use super::window::{relayout, repaint_area};

pub fn handles(message: u32) -> bool {
    matches!(
        message,
        WM_MOUSEMOVE
            | WM_MOUSELEAVE
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_CAPTURECHANGED
            | WM_CANCELMODE
    )
}

pub fn handle(window: HWND, message: u32, lparam: LPARAM) {
    match message {
        WM_MOUSEMOVE => settle(window, update(|model| model.pointer_moved(point(lparam)))),
        WM_MOUSELEAVE => settle(window, update(|model| model.pointer_left())),
        WM_LBUTTONDOWN => settle(window, update(|model| model.pressed(point(lparam)))),
        WM_LBUTTONUP => release(window, Some(point(lparam))),
        _ => release(window, None),
    }
}

fn point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from((lparam.0 & 0xFFFF) as i16),
        y: i32::from(((lparam.0 >> 16) & 0xFFFF) as i16),
    }
}

fn settle(window: HWND, effect: Option<Effect>) {
    match effect {
        Some(Effect::Scrolled) => relayout(window),
        Some(Effect::Grabbed) => {
            unsafe {
                SetCapture(window);
            }
            restyle(window);
        }
        Some(Effect::Restyled) => {
            restyle(window);
            follow_pointer(window);
            drop_capture_if_unheld(window);
        }
        Some(Effect::Idle) | None => {}
    }
}

fn restyle(window: HWND) {
    if let Some(thumb) = read(|model| model.layout.thumb).flatten() {
        repaint_area(window, thumb);
    }
}

fn follow_pointer(window: HWND) {
    if read(|model| model.grip.is_hot()) != Some(true) {
        return;
    }
    let mut request = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut request);
    }
}

fn drop_capture_if_unheld(window: HWND) {
    let held = read(|model| model.grip.is_held()).unwrap_or(false);
    if !held && unsafe { GetCapture() } == window {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
}

fn release(window: HWND, at: Option<POINT>) {
    if update(|model| model.released(at)) != Some(true) {
        return;
    }
    drop_capture_if_unheld(window);
    restyle(window);
    follow_pointer(window);
}
