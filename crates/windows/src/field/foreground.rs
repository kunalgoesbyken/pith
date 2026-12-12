use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};

use crate::system::process::{process_name, window_pid};

const SHELL_CLASSES: [&str; 5] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
];

pub(crate) fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

pub fn is_shell(hwnd: HWND) -> bool {
    SHELL_CLASSES.contains(&class_name(hwnd).as_str())
}

#[derive(Default)]
pub struct Foreground {
    window: isize,
}

impl Foreground {
    pub fn poll(&mut self) -> Option<String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_invalid() || hwnd.0 as isize == self.window {
            return None;
        }
        self.window = hwnd.0 as isize;
        let pid = window_pid(hwnd)?;
        if pid == std::process::id() || is_shell(hwnd) {
            return None;
        }
        process_name(pid)
    }
}
