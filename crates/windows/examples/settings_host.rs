use pith_core::{Config, ModelPreset};
use std::time::Instant;

use pith_windows::{Page, SettingsWindow};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow};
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

const TIME_FLAG: &str = "--time";

fn time_repaints(window: &SettingsWindow, rounds: u32) {
    let hwnd: HWND = window.hwnd();
    for page in Page::ALL {
        window.show_page(page);
        let start = Instant::now();
        for _ in 0..rounds {
            unsafe {
                let _ = RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN,
                );
            }
        }
        let each = start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds);
        println!("{page:?}: {each:.2} ms per full repaint");
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let active = arguments.iter().any(|argument| argument == "--active");
    let rounds = arguments
        .iter()
        .position(|argument| argument == TIME_FLAG)
        .and_then(|at| arguments.get(at + 1))
        .and_then(|count| count.parse::<u32>().ok());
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
    if let Some(rounds) = rounds {
        time_repaints(&window, rounds);
        return;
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
