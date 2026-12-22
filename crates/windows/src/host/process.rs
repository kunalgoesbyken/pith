use std::collections::HashMap;
use std::sync::OnceLock;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};
use windows::core::PWSTR;

pub fn window_title(hwnd: HWND) -> String {
    let capacity = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize + 1;
    let mut buffer = vec![0u16; capacity];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

pub fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Some(pith_core::app_name(&path).to_string())
    }
}

pub fn window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

const MAX_PARENT_STEPS: usize = 8;

fn parents() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return parents;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    parents
}

pub fn descends_from(pid: u32, ancestor: u32) -> bool {
    let parents = parents();
    let mut current = pid;
    for _ in 0..MAX_PARENT_STEPS {
        match parents.get(&current) {
            Some(&parent) if parent == ancestor => return true,
            Some(&parent) => current = parent,
            None => return false,
        }
    }
    false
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
