use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::system::process::{class_name, process_name, window_pid};

const SHELL_CLASSES: [&str; 5] = [
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
];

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
        if pid == std::process::id() || SHELL_CLASSES.contains(&class_name(hwnd).as_str()) {
            return None;
        }
        process_name(pid)
    }
}
