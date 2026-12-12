use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::PCWSTR;

use super::wide::wide;

pub fn single_instance(name: &str) -> bool {
    let name = wide(name);
    unsafe {
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr()));
        handle.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn blocked_by_rights(pid: u32) -> Option<String> {
    if pid == std::process::id() {
        return None;
    }
    match (own_integrity(), integrity_of(pid)) {
        (Ok(ours), Ok(theirs)) if theirs > ours => Some(format!(
            "it runs with higher rights than Pith (integrity {theirs:#x}, Pith {ours:#x}) and Windows does not let Pith read it; start it without Run as administrator"
        )),
        (Ok(_), Ok(_)) => None,
        (Err(error), _) | (_, Err(error)) => Some(format!(
            "Windows would not tell Pith how much rights it has ({error})"
        )),
    }
}

fn own_integrity() -> Result<u32, String> {
    static OWN: OnceLock<Result<u32, String>> = OnceLock::new();
    OWN.get_or_init(|| integrity_of(std::process::id())).clone()
}

fn integrity_of(pid: u32) -> Result<u32, String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|error| format!("process {pid}: {error}"))?;
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(process);
        opened.map_err(|error| format!("token of process {pid}: {error}"))?;
        let level = token_integrity(token);
        let _ = CloseHandle(token);
        level.map_err(|error| format!("integrity of process {pid}: {error}"))
    }
}

unsafe fn token_integrity(token: HANDLE) -> windows::core::Result<u32> {
    unsafe {
        let mut length = 0u32;
        let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut length);
        let mut buffer = vec![0u8; length as usize];
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            length,
            &mut length,
        )?;
        let label = buffer
            .as_ptr()
            .cast::<TOKEN_MANDATORY_LABEL>()
            .read_unaligned();
        let sid = label.Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).saturating_sub(1);
        Ok(*GetSidSubAuthority(sid, last))
    }
}
