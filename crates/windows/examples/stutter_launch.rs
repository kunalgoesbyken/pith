use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows::Win32::Security::{
    CreateRestrictedToken, DISABLE_MAX_PRIVILEGE, LUA_TOKEN, PSID, SID_AND_ATTRIBUTES,
    SetTokenInformation, TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
use windows::Win32::System::Threading::{
    CREATE_PROCESS_LOGON_FLAGS, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    CreateProcessWithTokenW, GetCurrentProcess, OpenProcessToken, PROCESS_INFORMATION, ResumeThread,
    STARTUPINFOW,
};
use windows::core::{Owned, PCWSTR, PWSTR, w};

const MEDIUM_INTEGRITY_SID: PCWSTR = w!("S-1-16-8192");

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn token_rights() -> TOKEN_ACCESS_MASK {
    TOKEN_ADJUST_DEFAULT
        | TOKEN_ADJUST_SESSIONID
        | TOKEN_ASSIGN_PRIMARY
        | TOKEN_DUPLICATE
        | TOKEN_QUERY
}

fn stage<T>(name: &str, result: windows::core::Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{name}: {error}"))
}

fn limited_token() -> Result<Owned<HANDLE>, String> {
    unsafe {
        let mut current = HANDLE::default();
        stage(
            "open token",
            OpenProcessToken(GetCurrentProcess(), token_rights(), &mut current),
        )?;
        let current = Owned::new(current);
        let mut limited = HANDLE::default();
        stage(
            "restrict token",
            CreateRestrictedToken(
                *current,
                DISABLE_MAX_PRIVILEGE | LUA_TOKEN,
                None,
                None,
                None,
                &mut limited,
            ),
        )?;
        let limited = Owned::new(limited);
        let mut sid = PSID::default();
        stage(
            "integrity sid",
            ConvertStringSidToSidW(MEDIUM_INTEGRITY_SID, &mut sid),
        )?;
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: sid,
                Attributes: SE_GROUP_INTEGRITY as u32,
            },
        };
        let labelled = SetTokenInformation(
            *limited,
            TokenIntegrityLevel,
            &label as *const _ as *const c_void,
            std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32,
        );
        let _ = LocalFree(Some(HLOCAL(sid.0)));
        stage("integrity label", labelled)?;
        Ok(limited)
    }
}

fn environment_block() -> Vec<u16> {
    let mut block = Vec::new();
    for (name, value) in std::env::vars_os() {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

fn spawn(parts: &[String]) -> Result<u32, String> {
    let token = limited_token()?;
    let quoted: Vec<String> = parts.iter().map(|part| format!("\"{part}\"")).collect();
    let mut command_line = wide(&quoted.join(" "));
    let environment = environment_block();
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        stage(
            "create process",
            CreateProcessWithTokenW(
                *token,
                CREATE_PROCESS_LOGON_FLAGS(0),
                PCWSTR::null(),
                Some(PWSTR(command_line.as_mut_ptr())),
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                Some(environment.as_ptr() as *const c_void),
                PCWSTR::null(),
                &startup,
                &mut info,
            ),
        )?;
        let _process = Owned::new(info.hProcess);
        let thread = Owned::new(info.hThread);
        if ResumeThread(*thread) == u32::MAX {
            return Err("resume process: failed".to_string());
        }
    }
    Ok(info.dwProcessId)
}

fn main() {
    let parts: Vec<String> = std::env::args().skip(1).collect();
    if parts.is_empty() {
        eprintln!("usage: stutter_launch <exe> [args...]");
        std::process::exit(2);
    }
    match spawn(&parts) {
        Ok(pid) => println!("{pid}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
