use std::collections::HashSet;
use std::sync::LazyLock;

use unicode_segmentation::UnicodeSegmentation;

use super::lexicon::{CODE_WORDS, PRIVATE_BRACKETED, PRIVATE_FIREFOX, SECRET_TERMS, TITLE_WORDS};

const MIN_SUBSTRING_CHARS: usize = 4;
const MIN_WITHIN_CHARS: usize = 7;
const WITHIN_ANYWHERE: &[&str] = &["login", "ログイン", "パスワード", "로그인", "비밀번호"];
const FIREFOX: &str = "firefox";

type Run = Vec<String>;

fn joins_words(c: char) -> bool {
    c.is_ascii() && !c.is_ascii_alphanumeric()
        || matches!(
            c,
            '\u{2018}' | '\u{2019}' | '\u{00b7}' | '\u{ff07}' | '\u{ff0e}' | '\u{ff1a}'
        )
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('\u{200b}', "")
        .unicode_words()
        .flat_map(|word| word.split(joins_words))
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn runs(entries: &[&str]) -> Vec<Run> {
    entries
        .iter()
        .map(|entry| words_of(entry))
        .filter(|run| !run.is_empty())
        .collect()
}

fn has_run(words: &[String], run: &[String]) -> bool {
    words.windows(run.len()).any(|window| window == run)
}

fn lowered(entries: &[&str]) -> HashSet<String> {
    entries.iter().map(|entry| entry.to_lowercase()).collect()
}

static TITLE_RUNS: LazyLock<Vec<Run>> = LazyLock::new(|| runs(TITLE_WORDS));
static FIREFOX_RUNS: LazyLock<Vec<Run>> = LazyLock::new(|| runs(PRIVATE_FIREFOX));
static BRACKETED: LazyLock<HashSet<String>> = LazyLock::new(|| lowered(PRIVATE_BRACKETED));
static CODES: LazyLock<HashSet<String>> = LazyLock::new(|| lowered(CODE_WORDS));
static WITHIN: LazyLock<Vec<String>> = LazyLock::new(|| {
    let single = TITLE_WORDS.iter().copied().filter(|entry| {
        entry.chars().count() >= MIN_WITHIN_CHARS
            && !entry.chars().any(|c| c.is_whitespace() || joins_words(c))
    });
    lowered(
        &single
            .chain(WITHIN_ANYWHERE.iter().copied())
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .collect()
});
static SUBSTRINGS: LazyLock<Vec<String>> = LazyLock::new(|| {
    lowered(SECRET_TERMS)
        .into_iter()
        .filter(|term| term.chars().count() >= MIN_SUBSTRING_CHARS)
        .collect()
});
static SHORT_RUNS: LazyLock<Vec<Run>> = LazyLock::new(|| {
    let short: Vec<&str> = SECRET_TERMS
        .iter()
        .copied()
        .filter(|term| term.chars().count() < MIN_SUBSTRING_CHARS)
        .collect();
    runs(&short)
});

fn bracketed(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut open = None;
    for (index, c) in text.char_indices() {
        match c {
            '(' | '[' | '\u{ff08}' => open = Some(index + c.len_utf8()),
            ')' | ']' | '\u{ff09}' => {
                if let Some(start) = open.take() {
                    found.push(text[start..index].trim());
                }
            }
            _ => {}
        }
    }
    found
}

pub fn is_private_title(title: &str) -> bool {
    let lowered = title.to_lowercase();
    let words = words_of(&lowered);
    TITLE_RUNS.iter().any(|run| has_run(&words, run))
        || WITHIN
            .iter()
            .any(|marker| lowered.contains(marker.as_str()))
        || bracketed(&lowered)
            .into_iter()
            .any(|inner| BRACKETED.contains(inner))
        || (words.iter().any(|word| word == FIREFOX)
            && FIREFOX_RUNS.iter().any(|run| has_run(&words, run)))
}

pub(super) fn has_secret_term(text: &str) -> bool {
    let lowered = text.to_lowercase();
    SUBSTRINGS
        .iter()
        .any(|term| lowered.contains(term.as_str()))
        || {
            let words = words_of(&lowered);
            SHORT_RUNS.iter().any(|run| has_run(&words, run))
        }
}

pub(super) fn has_code_word(text: &str) -> bool {
    words_of(text)
        .iter()
        .any(|word| CODES.contains(word.as_str()))
}
