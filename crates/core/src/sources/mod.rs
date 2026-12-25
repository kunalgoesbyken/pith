mod calendar;
mod clock;
mod ics;
mod link;
mod mail;
mod mbox;
mod store;

use serde::{Deserialize, Serialize};

use crate::Config;
use crate::civil::{DAY, HOUR, MINUTE, civil_from_days};
use crate::recent::{Window, looks_secret};

pub use calendar::{Appointment, appointment_entry};
pub use clock::Zone;
pub use ics::{MAX_ICS_BYTES, calendar_too_large, read_calendar};
pub use link::{Link, parse_link};
pub use mail::{Letter, letter_entry};
pub use mbox::{MAX_MBOX_BYTES, read_mbox};
pub use store::SourceStore;

pub const CALENDAR_BACK_DAYS: i64 = 1;
pub const CALENDAR_AHEAD_DAYS: i64 = 14;
pub const MAIL_DAYS: i64 = 14;
pub const RETENTION_DAYS: i64 = 30;
pub const MAX_ENTRIES: usize = 400;
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_TEXT_CHARS: usize = 700;
pub const SNIPPETS_PER_ENTRY: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Calendar,
    Outlook,
    Thunderbird,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Calendar, Self::Outlook, Self::Thunderbird];

    pub fn label(self) -> &'static str {
        match self {
            Self::Calendar => "Calendar",
            Self::Outlook => "Outlook",
            Self::Thunderbird => "Thunderbird",
        }
    }

    pub(crate) fn keep_days(self) -> i64 {
        match self {
            Self::Calendar => CALENDAR_BACK_DAYS + 1,
            Self::Outlook | Self::Thunderbird => MAIL_DAYS,
        }
    }

    pub(crate) fn ahead_days(self) -> i64 {
        match self {
            Self::Calendar | Self::Outlook => CALENDAR_AHEAD_DAYS + 2,
            Self::Thunderbird => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    pub title: String,
    pub text: String,
    pub at: u64,
}

impl Entry {
    pub(crate) fn bytes(&self) -> usize {
        self.title.len() + self.text.len()
    }

    pub(crate) fn stale(&self, now: u64) -> bool {
        let keep = self.kind.keep_days() * DAY;
        self.at < now.saturating_sub(keep.unsigned_abs())
    }

    pub(crate) fn expired(&self, now: u64) -> bool {
        let ahead = self.kind.ahead_days() * DAY;
        self.stale(now) || self.at > now.saturating_add(ahead.unsigned_abs())
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sources {
    entries: Vec<Entry>,
    windows: Vec<(usize, Window)>,
}

impl Sources {
    pub fn new(entries: &[Entry]) -> Self {
        let windows = entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                Window::connected(entry.kind.label(), &entry.title, &entry.text)
                    .map(|window| (index, window))
            })
            .collect();
        Self {
            entries: entries.to_vec(),
            windows,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn used<'a>(
        &'a self,
        config: &'a Config,
        now: u64,
    ) -> impl Iterator<Item = &'a Window> + 'a {
        self.windows
            .iter()
            .filter(move |(index, _)| {
                let entry = &self.entries[*index];
                config.uses_source(entry.kind) && !entry.expired(now)
            })
            .map(|(_, window)| window)
    }
}

pub(crate) fn public_only(text: String) -> String {
    if looks_secret(&text) {
        String::new()
    } else {
        text
    }
}

pub(crate) fn tidy(text: &str, limit: usize) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() >= limit {
            break;
        }
    }
    out.chars().take(limit).collect()
}

fn opens_tag(next: Option<char>) -> bool {
    next.is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!')
}

fn has_tags(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' && opens_tag(chars.peek().copied()) {
            return true;
        }
    }
    false
}

pub(crate) fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' if !inside && opens_tag(chars.peek().copied()) => inside = true,
            '>' if inside => {
                inside = false;
                out.push(' ');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub(crate) fn plain_text(text: &str) -> String {
    if has_tags(text) {
        strip_tags(text)
    } else {
        text.to_string()
    }
}

pub(crate) const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub(crate) const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(crate) fn weekday(days: i64) -> usize {
    (days + 4).rem_euclid(7) as usize
}

pub(crate) fn day_label(local_secs: i64) -> String {
    let days = local_secs.div_euclid(DAY);
    let (_, month, day) = civil_from_days(days);
    format!(
        "{} {} {}",
        WEEKDAYS[weekday(days)],
        day,
        MONTHS[(month - 1) as usize]
    )
}

pub(crate) fn clock_label(local_secs: i64) -> String {
    let secs = local_secs.rem_euclid(DAY);
    format!("{:02}:{:02}", secs / HOUR, secs % HOUR / MINUTE)
}
