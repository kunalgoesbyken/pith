use super::clock::Zone;
use super::{
    Entry, Kind, MAX_TEXT_CHARS, MAX_TITLE_CHARS, day_label, public_only, strip_tags, tidy,
};
use crate::recent::looks_confidential;

const NAME_CHARS: usize = 40;
const PREVIEW_CHARS: usize = 500;
const QUOTE_STARTS: [&str; 4] = [
    "-----original message",
    "from:",
    "sent from my",
    "get outlook for",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Letter {
    pub subject: String,
    pub sender: String,
    pub at: i64,
    pub body: String,
    pub html: bool,
}

fn is_quote_start(line: &str) -> bool {
    let lowered = line.to_lowercase();
    lowered.starts_with("on ") && lowered.trim_end().ends_with("wrote:")
        || QUOTE_STARTS.iter().any(|start| lowered.starts_with(start))
        || line.trim_end() == "--"
}

fn preview(body: &str, html: bool) -> String {
    let plain = if html {
        strip_tags(body)
    } else {
        body.to_string()
    };
    let mut kept = Vec::new();
    for line in plain.lines() {
        let line = line.trim();
        if is_quote_start(line) {
            break;
        }
        if !line.starts_with('>') && !line.is_empty() && !looks_confidential(line) {
            kept.push(line);
        }
    }
    tidy(&kept.join(" "), PREVIEW_CHARS)
}

pub fn letter_entry(kind: Kind, letter: &Letter, zone: Zone<'_>) -> Entry {
    let subject = public_only(tidy(&letter.subject, MAX_TITLE_CHARS));
    let subject = if subject.is_empty() {
        "No subject".to_string()
    } else {
        subject
    };
    let local = zone.to_local(letter.at);
    let sender = tidy(&letter.sender, NAME_CHARS);
    let head = if sender.is_empty() {
        format!("Mail on {}", day_label(local))
    } else {
        format!("Mail from {sender} on {}", day_label(local))
    };
    let mut lines = vec![subject.clone(), head];
    let body = preview(&letter.body, letter.html);
    if !body.is_empty() {
        lines.push(body);
    }
    Entry {
        kind,
        title: subject,
        text: lines.join("\n").chars().take(MAX_TEXT_CHARS).collect(),
        at: u64::try_from(letter.at).unwrap_or_default(),
    }
}
