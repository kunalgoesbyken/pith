use std::ffi::CString;
use std::process::Command;

use pith_core::Hardware;

const MEMORY_KEY: &str = "hw.memsize";
const VERSION_TOOL: &str = "sw_vers";
const VERSION_FLAG: &str = "-productVersion";
const BYTES_PER_MIB: u64 = 1024 * 1024;

fn memory_bytes() -> Option<u64> {
    let key = CString::new(MEMORY_KEY).ok()?;
    let mut bytes: u64 = 0;
    let mut size = std::mem::size_of::<u64>();
    let status = unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            std::ptr::from_mut(&mut bytes).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (status == 0).then_some(bytes)
}

pub fn hardware() -> Hardware {
    Hardware::detect(memory_bytes().unwrap_or(0) / BYTES_PER_MIB)
}

pub fn os_name() -> String {
    let version = Command::new(VERSION_TOOL)
        .arg(VERSION_FLAG)
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    format!("macOS {}, {}", version.trim(), std::env::consts::ARCH)
}
