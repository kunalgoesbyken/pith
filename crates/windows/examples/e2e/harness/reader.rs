use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, GetClipboardData, OpenClipboard,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, MSG,
    RegisterClassW, WINDOW_EX_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const DELAY_ENV: &str = "PITH_E2E_READER_MS";
const CLASS: PCWSTR = w!("PithE2EReader");
const STARTS_WITHIN: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(50);
const OPEN_TRIES: u32 = 100;

static DELAY_MS: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_CLIPBOARDUPDATE {
        std::thread::sleep(Duration::from_millis(DELAY_MS.load(Ordering::SeqCst)));
        read(window);
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn read(window: HWND) {
    for _ in 0..OPEN_TRIES {
        if unsafe { OpenClipboard(Some(window)) }.is_ok() {
            let _ = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)) };
            let _ = unsafe { CloseClipboard() };
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn serve_if_asked() -> bool {
    let Some(delay) = std::env::var(DELAY_ENV)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return false;
    };
    DELAY_MS.store(delay, Ordering::SeqCst);
    unsafe {
        let instance = GetModuleHandleW(None).expect("module").into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("pith-e2e-reader"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
        .expect("reader window");
        AddClipboardFormatListener(window).expect("clipboard listener");
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    }
    true
}

pub(crate) struct OtherReader(Child);

impl OtherReader {
    pub(crate) fn spawn(delay_ms: u64) -> Option<Self> {
        let child = Command::new(std::env::current_exe().ok()?)
            .env(DELAY_ENV, delay_ms.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let reader = Self(child);
        let started = Instant::now();
        while unsafe { FindWindowW(CLASS, None) }.is_err() {
            if started.elapsed() > STARTS_WITHIN {
                return None;
            }
            std::thread::sleep(POLL);
        }
        Some(reader)
    }
}

impl Drop for OtherReader {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
