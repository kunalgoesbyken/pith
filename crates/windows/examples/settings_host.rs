use pith_core::{Config, ModelPreset};
use pith_windows::SettingsWindow;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HCBT_ACTIVATE, HWND_BOTTOM, MSG,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, SetWindowsHookExW,
    ShowWindow, TranslateMessage, WH_CBT,
};

#[path = "common/sample.rs"]
mod sample;

unsafe extern "system" fn refuse_activation(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_ACTIVATE as i32 {
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn main() {
    let active = std::env::args().any(|argument| argument == "--active");
    unsafe {
        if !active {
            let _ = SetWindowsHookExW(WH_CBT, Some(refuse_activation), None, GetCurrentThreadId());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let window = SettingsWindow::open(
        &Config::default(),
        ModelPreset::Standard,
        &sample::sample_overview(),
    )
    .unwrap();
    let hwnd = window.hwnd();
    if active {
        window.show();
    } else {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
    println!("{}", hwnd.0 as isize);
    let mut message = MSG::default();
    while window.is_open() && unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
