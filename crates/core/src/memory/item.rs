use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use crate::Config;
use crate::civil::{SECONDS_PER_DAY, SECONDS_PER_HOUR, SECONDS_PER_MINUTE};
use crate::files::FUTURE_SLACK;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wrote,
    Saw,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub text: String,
    pub app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub full_title: String,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: Kind,
    pub text: String,
    pub app: String,
    pub title: String,
    pub full_title: String,
}

impl Item {
    pub(crate) fn fresh(&self, now: u64) -> bool {
        let oldest = now.saturating_sub(super::RETENTION.as_secs());
        let newest = now.saturating_add(FUTURE_SLACK.as_secs());
        (oldest..=newest).contains(&self.at)
    }

    pub(crate) fn is_kept_by(&self, config: &Config) -> bool {
        !config.is_blocked(&self.app)
            && config.remembers(&self.app)
            && !config.hides_title(&self.title)
            && !config.hides_title(&self.full_title)
    }

    pub(crate) fn bytes(&self) -> usize {
        self.text.len() + self.app.len() + self.title.len() + self.full_title.len()
    }

    pub(crate) fn key(&self) -> String {
        Self::key_of(&self.text)
    }

    pub(crate) fn key_of(text: &str) -> String {
        text.unicode_words()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Note {
    pub(crate) fn at(self, at: u64) -> Item {
        Item {
            kind: self.kind,
            text: self.text,
            app: self.app,
            title: self.title,
            full_title: self.full_title,
            at,
        }
    }
}

pub fn age_text(now: u64, at: u64) -> String {
    let seconds = now.saturating_sub(at);
    let plural = |count: u64, unit: &str| {
        if count == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{count} {unit}s ago")
        }
    };
    match seconds {
        s if s < SECONDS_PER_MINUTE => "just now".to_string(),
        s if s < SECONDS_PER_HOUR => plural(s / SECONDS_PER_MINUTE, "minute"),
        s if s < SECONDS_PER_DAY => plural(s / SECONDS_PER_HOUR, "hour"),
        s if s < 2 * SECONDS_PER_DAY => "yesterday".to_string(),
        s => plural(s / SECONDS_PER_DAY, "day"),
    }
}

pub fn matches_query(query: &str, fields: &[&str]) -> bool {
    let haystack = fields.join("\n").to_lowercase();
    query
        .split_whitespace()
        .all(|term| haystack.contains(&term.to_lowercase()))
}
