use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use super::item::{Item, Kind};
use super::{MAX_BYTES, RETENTION};
use crate::Config;
use crate::civil::{
    SECONDS_PER_DAY, SECONDS_PER_HOUR, SECONDS_PER_MINUTE, civil_from_days, days_from_civil,
};
use crate::files::fingerprint;
use crate::recent::{is_guarded, is_sensitive};

const MIB: usize = 1024 * 1024;
const MAX_IMPORT_BYTES: usize = 8 * MIB;

const NOT_AN_EXPORT: &str =
    "That file is not a Pith memory export. Choose a JSON file that Export wrote.";
const NOT_UTF8: &str = "That file is not saved as UTF-8 text, so Pith cannot read it.";
const UNREADABLE: &str = "Pith could not read that file.";
const EMPTY_FILE: &str = "That file has no items.";

#[derive(Deserialize)]
struct Record {
    kind: Kind,
    text: String,
    app: String,
    #[serde(default)]
    title: String,
    time: String,
}

fn digits(part: &str, width: usize) -> Option<i64> {
    if part.len() == width && part.bytes().all(|byte| byte.is_ascii_digit()) {
        part.parse().ok()
    } else {
        None
    }
}

fn unix_from_iso(text: &str) -> Option<u64> {
    let (date, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let date: Vec<&str> = date.split('-').collect();
    let clock: Vec<&str> = clock.split(':').collect();
    let [year, month, day] = date[..] else {
        return None;
    };
    let [hour, minute, second] = clock[..] else {
        return None;
    };
    let (year, month, day) = (digits(year, 4)?, digits(month, 2)?, digits(day, 2)?);
    let (hour, minute, second) = (digits(hour, 2)?, digits(minute, 2)?, digits(second, 2)?);
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let seconds = days * SECONDS_PER_DAY as i64
        + hour * SECONDS_PER_HOUR as i64
        + minute * SECONDS_PER_MINUTE as i64
        + second;
    Some(u64::try_from(seconds).unwrap_or(0))
}

pub fn import_json(text: &str) -> Result<Vec<Item>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let records: Vec<Record> = serde_json::from_str(text).map_err(|_| NOT_AN_EXPORT.to_string())?;
    records
        .into_iter()
        .enumerate()
        .map(|(index, record)| {
            let at = unix_from_iso(&record.time).ok_or_else(|| {
                format!(
                    "Item {} has a time Pith cannot read. Times look like 2026-12-24T10:30:00Z.",
                    index + 1
                )
            })?;
            Ok(Item {
                kind: record.kind,
                text: record.text,
                app: record.app,
                title: record.title,
                full_title: String::new(),
                at,
            })
        })
        .collect()
}

pub fn read_export(path: &Path) -> Result<Vec<Item>, String> {
    let file = File::open(path).map_err(|_| UNREADABLE.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_IMPORT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREADABLE.to_string())?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "That file is larger than {} MB, so Pith did not read it.",
            MAX_IMPORT_BYTES / MIB
        ));
    }
    let text = String::from_utf8(bytes).map_err(|_| NOT_UTF8.to_string())?;
    import_json(&text)
}

#[derive(Clone, Copy)]
pub(super) enum Skip {
    Expired,
    Blank,
    OverLimit,
    LeftOut,
    Private,
    Forgotten,
    Duplicate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub expired: usize,
    pub blank: usize,
    pub over_limit: usize,
    pub left_out: usize,
    pub private: usize,
    pub forgotten: usize,
    pub duplicate: usize,
}

impl Imported {
    pub(super) fn skip(&mut self, why: Skip) {
        match why {
            Skip::Expired => self.expired += 1,
            Skip::Blank => self.blank += 1,
            Skip::OverLimit => self.over_limit += 1,
            Skip::LeftOut => self.left_out += 1,
            Skip::Private => self.private += 1,
            Skip::Forgotten => self.forgotten += 1,
            Skip::Duplicate => self.duplicate += 1,
        }
    }

    pub fn notice(&self) -> String {
        let days = RETENTION.as_secs() / SECONDS_PER_DAY;
        let skipped: Vec<String> = [
            (self.expired, format!("outside the last {days} days")),
            (self.private, "that look private".to_string()),
            (
                self.left_out,
                "from apps or windows Pith keeps out".to_string(),
            ),
            (self.forgotten, "you forgot earlier".to_string()),
            (self.duplicate, "already saved".to_string()),
            (self.over_limit, "over the memory limit".to_string()),
            (self.blank, "with no words".to_string()),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, why)| format!("{count} {why}"))
        .collect();
        if skipped.is_empty() && self.added == 0 {
            return EMPTY_FILE.to_string();
        }
        let head = match self.added {
            0 => "Nothing imported.".to_string(),
            1 => "Imported 1 item.".to_string(),
            count => format!("Imported {count} items."),
        };
        let Some((last, rest)) = skipped.split_last() else {
            return head;
        };
        let list = if rest.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", rest.join(", "))
        };
        format!("{head} Skipped {list}.")
    }
}

pub(super) fn refusal(
    item: &Item,
    key: &str,
    config: &Config,
    now: u64,
    (known, forgotten): (&HashSet<String>, &HashSet<&str>),
) -> Option<Skip> {
    if !item.fresh(now) {
        Some(Skip::Expired)
    } else if key.is_empty() {
        Some(Skip::Blank)
    } else if item.bytes() > MAX_BYTES {
        Some(Skip::OverLimit)
    } else if !item.is_kept_by(config) || is_guarded(config, &item.app, &item.title) {
        Some(Skip::LeftOut)
    } else if is_sensitive(&item.text) {
        Some(Skip::Private)
    } else if forgotten.contains(fingerprint(key).as_str()) {
        Some(Skip::Forgotten)
    } else if known.contains(key) {
        Some(Skip::Duplicate)
    } else {
        None
    }
}
