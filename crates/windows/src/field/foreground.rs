use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, IsWindow};

use crate::host::process::{process_name, window_pid, window_title};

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
    last: isize,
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
        let name = process_name(pid)?;
        self.last = self.window;
        Some(name)
    }

    pub fn title(&self) -> Option<String> {
        let hwnd = HWND(self.last as _);
        (self.last != 0 && unsafe { IsWindow(Some(hwnd)) }.as_bool()).then(|| window_title(hwnd))
    }
}
