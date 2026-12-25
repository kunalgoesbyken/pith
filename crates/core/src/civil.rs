use std::time::Duration;

pub const SECONDS_PER_MINUTE: u64 = 60;
pub const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
pub const SECONDS_PER_DAY: u64 = 24 * SECONDS_PER_HOUR;
pub(crate) const MINUTE: i64 = SECONDS_PER_MINUTE as i64;
pub(crate) const HOUR: i64 = SECONDS_PER_HOUR as i64;
pub(crate) const DAY: i64 = SECONDS_PER_DAY as i64;

pub(crate) struct Weekday {
    pub(crate) name: &'static str,
    pub(crate) iso: &'static str,
    pub(crate) short: &'static [&'static str],
    pub(crate) short_is_a_word: bool,
}

pub(crate) const WEEKDAYS: [Weekday; 7] = [
    Weekday {
        name: "monday",
        iso: "1",
        short: &["mon"],
        short_is_a_word: false,
    },
    Weekday {
        name: "tuesday",
        iso: "2",
        short: &["tue", "tues"],
        short_is_a_word: false,
    },
    Weekday {
        name: "wednesday",
        iso: "3",
        short: &["wed"],
        short_is_a_word: false,
    },
    Weekday {
        name: "thursday",
        iso: "4",
        short: &["thu", "thur", "thurs"],
        short_is_a_word: false,
    },
    Weekday {
        name: "friday",
        iso: "5",
        short: &["fri"],
        short_is_a_word: false,
    },
    Weekday {
        name: "saturday",
        iso: "6",
        short: &["sat"],
        short_is_a_word: true,
    },
    Weekday {
        name: "sunday",
        iso: "7",
        short: &["sun"],
        short_is_a_word: true,
    },
];

pub(crate) fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let shifted = (month + 9) % 12;
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn utc_stamp(seconds: u64) -> String {
    let (year, month, day) = civil_from_days((seconds / SECONDS_PER_DAY) as i64);
    let of_day = seconds % SECONDS_PER_DAY;
    let (hour, minute, second) = (
        of_day / SECONDS_PER_HOUR,
        of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        of_day % SECONDS_PER_MINUTE,
    );
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

pub fn iso_utc(seconds: u64) -> String {
    format!("{}Z", utc_stamp(seconds))
}

pub fn iso_utc_millis(since_epoch: Duration) -> String {
    format!(
        "{}.{:03}Z",
        utc_stamp(since_epoch.as_secs()),
        since_epoch.subsec_millis()
    )
}
