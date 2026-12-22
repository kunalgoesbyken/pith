use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::PCWSTR;

use super::wide::wide;

const RETRY_EVERY: Duration = Duration::from_millis(250);

pub fn single_instance(name: &str) -> bool {
    let name = wide(name);
    unsafe {
        let Ok(handle) = CreateMutexW(None, true, PCWSTR(name.as_ptr())) else {
            return false;
        };
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if taken {
            let _ = CloseHandle(handle);
        }
        !taken
    }
}

pub fn wait_for_instance(name: &str, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        if single_instance(name) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(RETRY_EVERY);
    }
}
