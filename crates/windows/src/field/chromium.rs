use std::collections::BTreeSet;
use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EnumChildWindows, OBJID_CLIENT, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    WM_GETOBJECT,
};
use windows::core::{BOOL, Interface};

use crate::system::process::class_name;

const BROWSER_CLASS_PREFIX: &str = "Chrome_WidgetWin_";
const RENDER_CLASS: &str = "Chrome_RenderWidgetHostHWND";
const HONEYPOT_OBJECT_ID: isize = 1;
const HONEYPOT_TIMEOUT_MS: u32 = 200;

fn is_browser_class(name: &str) -> bool {
    name.len() > BROWSER_CLASS_PREFIX.len()
        && name
            .get(..BROWSER_CLASS_PREFIX.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(BROWSER_CLASS_PREFIX))
}

unsafe extern "system" fn collect_render_windows(hwnd: HWND, found: LPARAM) -> BOOL {
    if class_name(hwnd) == RENDER_CLASS {
        unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(hwnd);
    }
    BOOL(1)
}

fn render_windows(browser: HWND) -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            Some(browser),
            Some(collect_render_windows),
            LPARAM(&mut found as *mut Vec<HWND> as isize),
        );
    }
    found
}

fn answer_honeypot(render: HWND) -> bool {
    unsafe {
        SendMessageTimeoutW(
            render,
            WM_GETOBJECT,
            WPARAM(0),
            LPARAM(HONEYPOT_OBJECT_ID),
            SMTO_ABORTIFHUNG,
            HONEYPOT_TIMEOUT_MS,
            None,
        )
        .0 != 0
    }
}

fn use_name(browser: HWND) -> bool {
    unsafe {
        let mut raw: *mut c_void = std::ptr::null_mut();
        if AccessibleObjectFromWindow(browser, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw)
            .is_err()
            || raw.is_null()
        {
            return false;
        }
        IAccessible::from_raw(raw)
            .get_accName(&VARIANT::from(CHILDID_SELF as i32))
            .is_ok()
    }
}

fn wake(browser: HWND) -> bool {
    render_windows(browser).into_iter().any(answer_honeypot) && use_name(browser)
}

#[derive(Default)]
pub struct Awake(BTreeSet<u32>);

impl Awake {
    pub fn ensure(&mut self, browser: HWND, pid: u32) {
        if self.0.contains(&pid) || !is_browser_class(&class_name(browser)) {
            return;
        }
        if wake(browser) {
            self.0.insert(pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_browser_class;

    #[test]
    fn only_top_level_chromium_windows_count() {
        for (name, expected) in [
            ("Chrome_WidgetWin_0", true),
            ("Chrome_WidgetWin_1", true),
            ("chrome_widgetwin_1", true),
            ("Chrome_WidgetWin_", false),
            ("Chrome_RenderWidgetHostHWND", false),
            ("Chrome_WidgetWiné_1", false),
            ("Notepad", false),
            ("", false),
        ] {
            assert_eq!(is_browser_class(name), expected, "{name}");
        }
    }
}
