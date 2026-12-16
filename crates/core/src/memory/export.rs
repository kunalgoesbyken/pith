use serde::Serialize;

use super::item::{Item, Kind};
use crate::civil::civil_from_days;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
const SECONDS_PER_HOUR: u64 = 60 * 60;
const SECONDS_PER_MINUTE: u64 = 60;

#[derive(Serialize)]
struct Exported<'a> {
    kind: Kind,
    text: &'a str,
    app: &'a str,
    title: &'a str,
    time: String,
}

fn iso_utc(seconds: u64) -> String {
    let (year, month, day) = civil_from_days((seconds / SECONDS_PER_DAY) as i64);
    let of_day = seconds % SECONDS_PER_DAY;
    let (hour, minute, second) = (
        of_day / SECONDS_PER_HOUR,
        of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        of_day % SECONDS_PER_MINUTE,
    );
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn export_json(items: &[Item]) -> Result<String, String> {
    let records: Vec<Exported> = items
        .iter()
        .map(|item| Exported {
            kind: item.kind,
            text: &item.text,
            app: &item.app,
            title: &item.title,
            time: iso_utc(item.at),
        })
        .collect();
    serde_json::to_string_pretty(&records).map_err(|error| error.to_string())
}
