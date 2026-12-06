use std::collections::HashSet;
use std::time::Instant;

use unicode_segmentation::UnicodeSegmentation;

use super::RAW_CHARS;
use crate::context::nearby::plain;
use crate::{Config, FieldSnapshot, LINE_BREAKS};

pub(super) const MAX_WINDOW_CHARS: usize = 3000;
pub(super) const MAX_SNIPPETS: usize = 40;
pub(crate) const MAX_TITLE_CHARS: usize = 200;
const MIN_SNIPPET_GRAPHEMES: usize = 24;
const MAX_SNIPPET_GRAPHEMES: usize = 200;
const MAX_DIGIT_RUN: usize = 12;
const LETTERS_PER_SYMBOL: usize = 3;
const OPAQUE_WORD_CHARS: usize = 40;
const OPAQUE_MIXED_CHARS: usize = 24;
const GUARDED_TITLES: &[&str] = &[
    "incognito",
    "(guest)",
    "inprivate",
    "private browsing",
    "private window",
    "sign in",
    "sign-in",
    "signin",
    "log in",
    "log-in",
    "login",
    "password",
    "passcode",
    "verification code",
    "two-factor",
];
const SECRET_CUES: &[&str] = &[
    "password",
    "passcode",
    "secret",
    "api key",
    "private key",
    "verification code",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glimpse {
    pub app: String,
    pub title: String,
    pub text: String,
    pub at: Instant,
    pub window: isize,
}

pub fn is_private_title(title: &str) -> bool {
    let lowered = title.to_lowercase();
    GUARDED_TITLES.iter().any(|marker| lowered.contains(marker))
}

pub(crate) fn may_keep(field: &FieldSnapshot, text: &str) -> bool {
    !field.private_window && !looks_secret(text)
}

pub(crate) fn is_guarded(config: &Config, app: &str, title: &str) -> bool {
    config.is_blocked(app) || is_private_title(title)
}

pub fn admits(config: &Config, app: &str, title: &str) -> bool {
    config.uses_recent() && !is_guarded(config, app, title)
}

pub fn may_ask(config: &Config, app: &str, title: &str) -> bool {
    config.uses_ask() && !is_guarded(config, app, title)
}

pub fn may_look(config: &Config, app: &str, title: &str) -> bool {
    (config.uses_recent() || config.uses_memory()) && !is_guarded(config, app, title)
}

fn longest_digit_run(text: &str) -> usize {
    let (mut best, mut run, mut joined) = (0, 0, false);
    for c in text.chars() {
        if c.is_ascii_digit() {
            run += 1;
            joined = false;
            best = best.max(run);
        } else if matches!(c, ' ' | '-') && run > 0 && !joined {
            joined = true;
        } else {
            run = 0;
            joined = false;
        }
    }
    best
}

fn is_wordy(text: &str) -> bool {
    let visible = text.chars().filter(|c| !c.is_whitespace()).count();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    letters * LETTERS_PER_SYMBOL >= visible
}

fn is_opaque(word: &str) -> bool {
    let length = word.chars().count();
    let digits = word.chars().any(char::is_numeric);
    let letters = word.chars().any(char::is_alphabetic);
    length >= OPAQUE_WORD_CHARS || (length >= OPAQUE_MIXED_CHARS && digits && letters)
}

pub(crate) fn looks_secret(text: &str) -> bool {
    let lowered = text.to_lowercase();
    text.contains("://")
        || longest_digit_run(text) > MAX_DIGIT_RUN
        || text.split_whitespace().any(is_opaque)
        || SECRET_CUES.iter().any(|cue| lowered.contains(cue))
}

fn clip(text: &str) -> &str {
    let Some((end, _)) = text.grapheme_indices(true).nth(MAX_SNIPPET_GRAPHEMES) else {
        return text;
    };
    let head = &text[..end];
    match head.rsplit_once(char::is_whitespace) {
        Some((words, _)) if words.len() >= head.len() / 2 => words.trim_end(),
        _ => head.trim_end(),
    }
}

fn units(text: &str) -> Vec<String> {
    let raw: String = text.chars().take(RAW_CHARS).collect();
    let mut units = Vec::new();
    for line in raw.split(LINE_BREAKS) {
        let line = plain(line);
        if looks_secret(&line) {
            continue;
        }
        units.extend(
            line.unicode_sentences()
                .map(|sentence| clip(sentence.trim()).to_string())
                .filter(|unit| !unit.is_empty()),
        );
    }
    units
}

fn graphemes(text: &str) -> usize {
    text.graphemes(true).count()
}

#[derive(Default)]
struct Builder {
    kept: Vec<String>,
    seen: HashSet<String>,
    chars: usize,
    current: String,
}

impl Builder {
    fn full(&self) -> bool {
        self.kept.len() >= MAX_SNIPPETS || self.chars >= MAX_WINDOW_CHARS
    }

    fn flush(&mut self) {
        let snippet = std::mem::take(&mut self.current);
        let sound = graphemes(&snippet) >= MIN_SNIPPET_GRAPHEMES
            && is_wordy(&snippet)
            && !looks_secret(&snippet)
            && self.seen.insert(snippet.to_lowercase());
        if sound {
            self.chars += snippet.chars().count();
            self.kept.push(snippet);
        }
    }

    fn add(&mut self, unit: &str) {
        if !self.current.is_empty()
            && graphemes(&self.current) + 1 + graphemes(unit) > MAX_SNIPPET_GRAPHEMES
        {
            self.flush();
        }
        if !self.current.is_empty() {
            self.current.push(' ');
        }
        self.current.push_str(unit);
        if graphemes(&self.current) >= MIN_SNIPPET_GRAPHEMES {
            self.flush();
        }
    }
}

pub(crate) fn snippets(text: &str) -> Vec<String> {
    let mut builder = Builder::default();
    for unit in units(text) {
        builder.add(&unit);
        if builder.full() {
            break;
        }
    }
    builder.flush();
    builder.kept.truncate(MAX_SNIPPETS);
    builder.kept
}
