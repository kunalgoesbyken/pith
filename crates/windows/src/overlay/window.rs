use std::sync::Once;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};

use pith_core::{log, log_once};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GetWindowLongPtrW, HWND_TOPMOST,
    MA_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_DISPLAY_AFFINITY,
    WM_MOUSEACTIVATE, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::fade;
use super::raster::Raster;
use super::screen::ScreenDc;
use crate::system::os;
use crate::ui;

pub const OVERLAY_CLASS: PCWSTR = w!("PithGhostText");
pub const SOURCE_CLASS: PCWSTR = w!("PithSourceChip");
pub const LISTENING_CLASS: PCWSTR = w!("PithListening");
const ORIGIN: POINT = POINT { x: 0, y: 0 };
const EXCLUDE_FROM_CAPTURE_BUILD: u32 = 19041;
static AFFINITY_FAILED: Once = Once::new();
static AFFINITY_EMPTY_BOX: Once = Once::new();

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wparam.0 == fade::TIMER => {
            fade::advance(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn set_affinity(hwnd: HWND, affinity: WINDOW_DISPLAY_AFFINITY) -> windows::core::Result<()> {
    unsafe { SetWindowDisplayAffinity(hwnd, affinity) }.or_else(|first| {
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let layered = WS_EX_LAYERED.0 as isize;
        if style & layered == 0 {
            return Err(first);
        }
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !layered) };
        let retried = unsafe { SetWindowDisplayAffinity(hwnd, affinity) };
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style) };
        retried.map_err(|_| first)
    })
}

pub(crate) fn set_capture_exclusion(hwnd: HWND, hidden: bool) -> bool {
    let affinity = if hidden {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    match set_affinity(hwnd, affinity) {
        Ok(()) => {
            if hidden && os::build().is_some_and(|build| build < EXCLUDE_FROM_CAPTURE_BUILD) {
                AFFINITY_EMPTY_BOX.call_once(|| {
                    log("this Windows build cannot hide Pith from screen capture completely: a capture shows an empty box where a suggestion is");
                });
            }
            true
        }
        Err(error) => {
            AFFINITY_FAILED.call_once(|| {
                log(&format!(
                    "could not hide Pith from screen capture: {error}; suggestions stay visible in captures"
                ));
            });
            false
        }
    }
}

pub struct Layered {
    hwnd: HWND,
    visible: bool,
    hidden_from_capture: bool,
}

impl Layered {
    pub fn create(class: PCWSTR) -> windows::core::Result<Self> {
        unsafe {
            let instance = ui::instance()?;
            ui::register_class(&ui::window_class(Some(procedure), instance, class));
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW,
                class,
                w!("pith"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?;
            Ok(Self {
                hwnd,
                visible: false,
                hidden_from_capture: false,
            })
        }
    }

    pub fn hide_from_capture(&mut self, hidden: bool) {
        if hidden != self.hidden_from_capture && set_capture_exclusion(self.hwnd, hidden) {
            self.hidden_from_capture = hidden;
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn present(
        &mut self,
        screen: &ScreenDc,
        raster: &Raster,
        destination: POINT,
        animated: bool,
    ) {
        if !self.visible {
            fade::reset(self.hwnd, animated);
        }
        let updated = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                Some(screen.0),
                Some(&destination),
                Some(&raster.size),
                Some(raster.source()),
                Some(&ORIGIN),
                COLORREF(0),
                Some(&fade::blend(fade::step(self.hwnd))),
                ULW_ALPHA,
            )
        };
        if let Err(error) = updated {
            log_once(&format!("could not draw the suggestion window: {error}"));
        }
        self.reveal();
    }

    pub fn hide(&mut self) {
        if !self.visible {
            return;
        }
        fade::stop(self.hwnd);
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
    }

    fn reveal(&mut self) {
        if !self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            fade::start(self.hwnd);
            self.visible = true;
        }
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

impl Drop for Layered {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
