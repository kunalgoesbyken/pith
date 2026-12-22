use std::collections::HashSet;

use unicode_segmentation::UnicodeSegmentation;

use super::figures::figures;
use crate::style::{script_of, spaces_words};

const SPACED_RUN: usize = 4;
const UNSPACED_RUN: usize = 8;
const COPIED_SHARE: f32 = 0.7;
const LABEL_WORDS: usize = 3;
const BULLETS: [char; 5] = ['-', '*', '\u{2022}', '\u{b7}', '\u{2013}'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Looped,
    Placeholder,
    ListMarker,
    HeaderLabel,
    OtherScript,
    Copied,
}

impl Flaw {
    pub fn name(self) -> &'static str {
        match self {
            Self::Looped => "loop",
            Self::Placeholder => "placeholder",
            Self::ListMarker => "list marker",
            Self::HeaderLabel => "header",
            Self::OtherScript => "other script",
            Self::Copied => "copied",
        }
    }
}

fn words(text: &str) -> Vec<String> {
    text.unicode_words().map(str::to_lowercase).collect()
}

fn run_length(text: &str) -> usize {
    if spaces_words(text) {
        SPACED_RUN
    } else {
        UNSPACED_RUN
    }
}

fn repeats_a_sentence(reply: &str) -> bool {
    let mut seen = HashSet::new();
    reply
        .unicode_sentences()
        .map(|sentence| words(sentence).join(" "))
        .filter(|sentence| !sentence.is_empty())
        .any(|sentence| !seen.insert(sentence))
}

fn repeats_a_run(reply: &str) -> bool {
    let words = words(reply);
    let run = run_length(reply);
    let mut seen = HashSet::new();
    words.windows(run).any(|window| !seen.insert(window))
}

fn has_placeholder(reply: &str) -> bool {
    [('[', ']'), ('{', '}')].into_iter().any(|(open, close)| {
        reply.split_once(open).is_some_and(|(_, rest)| {
            rest.split_once(close)
                .is_some_and(|(inside, _)| inside.chars().any(char::is_alphabetic))
        })
    })
}

fn starts_with_marker(reply: &str) -> bool {
    let reply = reply.trim_start();
    if reply.starts_with(BULLETS) {
        return reply.chars().nth(1).is_some_and(char::is_whitespace);
    }
    figures(reply)
        .first()
        .is_some_and(|range| range.start == 0 && reply[range.end..].starts_with(['.', ')']))
}

pub(crate) fn is_header_line(line: &str, prompt: &str) -> bool {
    let Some((label, _)) = line.split_once(':') else {
        return false;
    };
    let label = label.trim();
    let named = label.unicode_words().count();
    named > 0
        && named <= LABEL_WORDS
        && !label.contains(char::is_numeric)
        && prompt
            .lines()
            .any(|line| line.trim_start().starts_with(&format!("{label}:")))
}

fn other_script(reply: &str, heard: &str) -> bool {
    matches!((script_of(reply), script_of(heard)), (Some(a), Some(b)) if a != b)
}

fn copied(reply: &str, heard: &str) -> bool {
    let run = run_length(reply);
    let reply = words(reply);
    if reply.len() < run {
        return false;
    }
    let heard = words(heard);
    let known: HashSet<&[String]> = heard.windows(run).collect();
    let mut covered = vec![false; reply.len()];
    for (start, window) in reply.windows(run).enumerate() {
        if known.contains(window) {
            covered[start..start + run].fill(true);
        }
    }
    let share = covered.iter().filter(|c| **c).count() as f32 / reply.len() as f32;
    share >= COPIED_SHARE
}

pub fn flaw(reply: &str, heard: &str) -> Option<Flaw> {
    if repeats_a_sentence(reply) || repeats_a_run(reply) {
        Some(Flaw::Looped)
    } else if has_placeholder(reply) {
        Some(Flaw::Placeholder)
    } else if starts_with_marker(reply) {
        Some(Flaw::ListMarker)
    } else if other_script(reply, heard) {
        Some(Flaw::OtherScript)
    } else if copied(reply, heard) {
        Some(Flaw::Copied)
    } else {
        None
    }
}
