use std::collections::HashSet;

use super::LINE_BREAKS;
use crate::context::policy::is_prose;

const MIN_WORDS: usize = 2;
const MAX_WORDS: usize = 14;
const MAX_CHARS: usize = 120;
const MIN_MARKS: usize = 2;
const MARKS_PER_WORD: usize = 3;
const MIN_MARK_LETTERS: usize = 2;
const MAX_MARK_LETTERS: usize = 5;
const MAX_STRETCH: usize = 3;
const VOWELS: &str = "aeiouy";
const CLOCK_UNITS: [&str; 6] = ["am", "pm", "hr", "hrs", "min", "mins"];

const ABBREVIATIONS: &[&str] = &[
    "abt", "appt", "asap", "b4", "bc", "bday", "btw", "cuz", "def", "eod", "eow", "eta", "fri",
    "fyi", "idk", "imo", "lmk", "mon", "msg", "mtg", "np", "nvm", "ok", "ooo", "pls", "plz", "ppl",
    "prob", "pto", "resched", "rn", "tbd", "tbh", "tho", "thru", "thu", "thur", "thurs", "thx",
    "tmr", "tmrw", "tmw", "tue", "tues", "ty", "u", "ur", "w/", "wfh", "wk", "wknd", "yrs",
];

const OPENERS: &[&str] = &[
    "a",
    "all",
    "also",
    "am",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "but",
    "can",
    "could",
    "dear",
    "did",
    "do",
    "does",
    "for",
    "good",
    "got",
    "great",
    "have",
    "hello",
    "hey",
    "hi",
    "how",
    "i",
    "if",
    "is",
    "it",
    "just",
    "let",
    "looks",
    "noted",
    "no",
    "not",
    "ok",
    "okay",
    "perfect",
    "please",
    "sorry",
    "sounds",
    "sure",
    "thank",
    "thanks",
    "that",
    "the",
    "there",
    "this",
    "to",
    "understood",
    "was",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "who",
    "why",
    "will",
    "would",
    "yes",
    "yep",
    "you",
    "your",
    "about",
    "after",
    "before",
    "by",
    "call",
    "from",
    "glad",
    "happy",
    "here",
    "in",
    "kindly",
    "may",
    "meet",
    "might",
    "need",
    "now",
    "on",
    "once",
    "see",
    "send",
    "shall",
    "should",
    "so",
    "still",
    "then",
    "unfortunately",
    "want",
    "with",
];

const FACT_WORDS: &[&str] = &[
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "january",
    "february",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "today",
    "tomorrow",
    "yesterday",
    "tonight",
    "noon",
    "midnight",
    "morning",
    "afternoon",
    "evening",
    "weekend",
    "week",
    "month",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoughNote {
    pub(crate) body: String,
    pub(crate) boundary: String,
}

fn words(line: &str) -> Vec<&str> {
    line.split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/'))
        .filter(|word| !word.is_empty())
        .collect()
}

fn is_clock(word: &str) -> bool {
    let digits = word.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && CLOCK_UNITS.contains(&word[digits..].to_lowercase().as_str())
}

fn is_vowelless(word: &str) -> bool {
    let letters = word.chars().count();
    (MIN_MARK_LETTERS..=MAX_MARK_LETTERS).contains(&letters)
        && word.chars().all(|c| c.is_ascii_alphabetic())
        && !word
            .chars()
            .any(|c| VOWELS.contains(c.to_ascii_lowercase()))
}

fn is_mark(word: &str) -> bool {
    ABBREVIATIONS.contains(&word.to_lowercase().as_str()) || is_clock(word) || is_vowelless(word)
}

fn is_link(word: &str) -> bool {
    word.contains("://") || word.contains('@') || word.contains('\\')
}

pub(crate) fn rough_note(before: &str) -> Option<RoughNote> {
    let line = before.rsplit(LINE_BREAKS).next().unwrap_or_default();
    let body = line.trim();
    let boundary = &line[line.trim_end().len()..];
    let tokens = words(body);
    let marks = tokens.iter().filter(|word| is_mark(word)).count();
    let fits = (MIN_WORDS..=MAX_WORDS).contains(&tokens.len())
        && body.chars().count() <= MAX_CHARS
        && !tokens.iter().any(|word| is_link(word))
        && is_prose(body);
    (fits && marks >= MIN_MARKS && marks * MARKS_PER_WORD >= tokens.len()).then(|| RoughNote {
        body: body.to_string(),
        boundary: boundary.to_string(),
    })
}

struct Runs {
    letters: Vec<String>,
    numbers: Vec<String>,
}

fn runs(text: &str) -> Runs {
    let mut letters = Vec::new();
    let mut numbers = Vec::new();
    let mut letter = String::new();
    let mut number = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphabetic() {
            letter.extend(c.to_lowercase());
        } else if !letter.is_empty() {
            letters.push(std::mem::take(&mut letter));
        }
        if c.is_ascii_digit() {
            number.push(c);
        } else if !number.is_empty() {
            numbers.push(std::mem::take(&mut number));
        }
    }
    Runs { letters, numbers }
}

fn is_subsequence(short: &str, long: &str) -> bool {
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|l| l == c))
}

fn spells_out(note: &str, word: &str) -> bool {
    note.chars().next() == word.chars().next()
        && note.chars().count() >= MIN_MARK_LETTERS
        && word.chars().count() <= note.chars().count() * MAX_STRETCH
        && is_subsequence(note, word)
}

fn comes_from(known: &HashSet<&str>, word: &str) -> bool {
    known.contains(word) || known.iter().any(|note| spells_out(note, word))
}

struct Word {
    lowered: String,
    capital: bool,
    opens_sentence: bool,
}

fn written_words(text: &str) -> Vec<Word> {
    let mut found = Vec::new();
    let mut opens_sentence = true;
    let mut word = String::new();
    let mut capital = false;
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphabetic() {
            if word.is_empty() {
                capital = c.is_uppercase();
            }
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            found.push(Word {
                lowered: word.to_lowercase(),
                capital,
                opens_sentence,
            });
            word.clear();
            opens_sentence = false;
        }
        if matches!(c, '.' | '!' | '?' | '\u{2026}') {
            opens_sentence = true;
        }
    }
    found
}

pub(crate) fn adds_nothing(note: &str, expansion: &str) -> bool {
    let (original, written) = (runs(note), runs(expansion));
    let known: HashSet<&str> = original.letters.iter().map(String::as_str).collect();
    let keeps_numbers = original.numbers.iter().all(|n| written.numbers.contains(n))
        && written.numbers.iter().all(|n| original.numbers.contains(n));
    keeps_numbers
        && written_words(expansion).iter().all(|word| {
            let opener = word.opens_sentence && OPENERS.contains(&word.lowered.as_str());
            let guarded = (word.capital && word.lowered != "i" && !opener)
                || FACT_WORDS.contains(&word.lowered.as_str());
            !guarded || comes_from(&known, &word.lowered)
        })
}
