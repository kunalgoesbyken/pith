use pith_core::{SECONDS_PER_DAY, civil_from_days, days_from_civil};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;

pub const DAY: i64 = SECONDS_PER_DAY as i64;
const FIRST_YEAR: i64 = 1601;
const LAST_YEAR: i64 = 30_000;

pub fn local_time() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

pub fn systemtime_of(secs: i64) -> SYSTEMTIME {
    let days = secs.div_euclid(DAY);
    let rest = secs.rem_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: day as u16,
        wDayOfWeek: 0,
        wHour: (rest / 3600) as u16,
        wMinute: (rest % 3600 / 60) as u16,
        wSecond: (rest % 60) as u16,
        wMilliseconds: 0,
    }
}

fn secs_of(time: &SYSTEMTIME) -> i64 {
    days_from_civil(
        i64::from(time.wYear),
        i64::from(time.wMonth),
        i64::from(time.wDay),
    ) * DAY
        + i64::from(time.wHour) * 3600
        + i64::from(time.wMinute) * 60
        + i64::from(time.wSecond)
}

pub fn utc_offset_at(utc: i64) -> i64 {
    let (year, _, _) = civil_from_days(utc.div_euclid(DAY));
    if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
        return 0;
    }
    let universal = systemtime_of(utc);
    let mut local = SYSTEMTIME::default();
    match unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &universal, &mut local) } {
        Ok(()) => secs_of(&local) - utc,
        Err(_) => 0,
    }
}
