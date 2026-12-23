use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

pub fn build() -> Option<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    unsafe { RtlGetVersion(&mut info) }
        .is_ok()
        .then_some(info.dwBuildNumber)
}

const FIRST_WINDOWS_11_BUILD: u32 = 22_000;

pub fn edition() -> &'static str {
    match build() {
        Some(build) if build >= FIRST_WINDOWS_11_BUILD => "Windows 11",
        Some(_) => "Windows 10",
        None => "",
    }
}

pub fn name() -> String {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    if unsafe { RtlGetVersion(&mut info) }.is_ok() {
        format!(
            "Windows {}.{}.{}",
            info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
        )
    } else {
        "Windows".to_string()
    }
}
