use super::LINE_BREAKS;
use crate::civil::WEEKDAYS;
use crate::context::policy::is_prose;

const MIN_WORDS: usize = 2;
const MAX_WORDS: usize = 14;
const MAX_CHARS: usize = 120;
const MIN_MARKS: usize = 2;
const MARKS_PER_WORD: usize = 3;
const MIN_MARK_LETTERS: usize = 2;
const MAX_MARK_LETTERS: usize = 5;
const MIN_CONTENT_LETTERS: usize = 2;
const MIN_SPELLED_LETTERS: usize = 3;
const MIN_STEM_LETTERS: usize = 3;
const MAX_STEM_CUT: usize = 3;
const MAX_STRETCH: usize = 3;
const MAX_ENCLITIC_LETTERS: usize = 2;
const APOSTROPHE: char = '\'';
const VOWELS: &str = "aeiouy";
const CLOCK_UNITS: [&str; 6] = ["am", "pm", "hr", "hrs", "min", "mins"];

const ABBREVIATIONS: &[(&str, &str)] = &[
    ("abt", "about"),
    ("appt", "appointment"),
    ("asap", "as soon as possible"),
    ("b4", "before"),
    ("bc", "because"),
    ("bday", "birthday"),
    ("btw", "by the way"),
    ("cuz", "because"),
    ("def", "definitely"),
    ("eod", "end of day"),
    ("eow", "end of week"),
    ("eta", "estimated time of arrival"),
    ("fyi", "for your information"),
    ("idk", "i dont know"),
    ("imo", "in my opinion"),
    ("lmk", "let me know"),
    ("msg", "message"),
    ("mtg", "meeting"),
    ("np", "no problem"),
    ("nvm", "never mind"),
    ("ok", "okay"),
    ("ooo", "out of office"),
    ("pls", "please"),
    ("plz", "please"),
    ("ppl", "people"),
    ("prob", "probably"),
    ("pto", "paid time off"),
    ("resched", "reschedule"),
    ("rn", "right now"),
    ("tbd", "to be determined"),
    ("tbh", "to be honest"),
    ("tho", "though"),
    ("thru", "through"),
    ("thx", "thank you"),
    ("tmr", "tomorrow"),
    ("tmrw", "tomorrow"),
    ("tmw", "tomorrow"),
    ("ty", "thank you"),
    ("u", "you"),
    ("ur", "your"),
    ("w/", "with"),
    ("wfh", "work from home"),
    ("wk", "week"),
    ("wknd", "weekend"),
    ("yrs", "years"),
];

const FUNCTION_WORDS: &[&str] = &[
    "a", "am", "an", "and", "any", "are", "as", "at", "be", "been", "but", "by", "can", "could",
    "did", "do", "does", "for", "from", "had", "has", "have", "he", "i", "if", "in", "into", "is",
    "it", "its", "may", "me", "might", "my", "of", "ok", "okay", "on", "or", "our", "she", "shall",
    "should", "so", "that", "the", "their", "them", "there", "these", "they", "this", "those",
    "to", "us", "was", "we", "were", "will", "with", "would", "you", "your",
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

fn abbreviation(word: &str) -> Option<&'static str> {
    let lowered = word.to_lowercase();
    ABBREVIATIONS
        .iter()
        .find(|(short, _)| *short == lowered)
        .map(|(_, long)| *long)
        .or_else(|| {
            WEEKDAYS
                .iter()
                .find(|day| !day.short_is_a_word && day.short.contains(&lowered.as_str()))
                .map(|day| day.name)
        })
}

fn is_clock(word: &str) -> bool {
    let digits = word.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && CLOCK_UNITS.contains(&word[digits..].to_lowercase().as_str())
}

fn is_acronym(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_uppercase())
}

fn is_vowelless(word: &str) -> bool {
    let letters = word.chars().count();
    (MIN_MARK_LETTERS..=MAX_MARK_LETTERS).contains(&letters)
        && word.chars().all(|c| c.is_ascii_alphabetic())
        && !is_acronym(word)
        && !word
            .chars()
            .any(|c| VOWELS.contains(c.to_ascii_lowercase()))
}

fn is_real_mark(word: &str) -> bool {
    abbreviation(word).is_some() || is_clock(word)
}

fn is_mark(word: &str) -> bool {
    is_real_mark(word) || is_vowelless(word)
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
    let note = fits
        && tokens.iter().any(|word| is_real_mark(word))
        && marks >= MIN_MARKS
        && marks * MARKS_PER_WORD >= tokens.len();
    note.then(|| RoughNote {
        body: body.to_string(),
        boundary: boundary.to_string(),
    })
}

fn numbers(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .collect()
}

fn spoken(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphabetic() {
            word.extend(c.to_lowercase());
        } else if matches!(c, '\'' | '\u{2019}') && !word.is_empty() {
            word.push(APOSTROPHE);
        } else if !word.is_empty() {
            let finished = std::mem::take(&mut word);
            found.push(finished.trim_end_matches(APOSTROPHE).to_string());
        }
    }
    found
}

fn joined(word: &str) -> String {
    word.chars().filter(|c| *c != APOSTROPHE).collect()
}

fn letters(text: &str) -> Vec<String> {
    spoken(text).iter().map(|word| joined(word)).collect()
}

fn is_function(word: &str) -> bool {
    match word.split_once(APOSTROPHE) {
        Some((stem, tail)) => {
            tail.chars().count() <= MAX_ENCLITIC_LETTERS
                && (is_function(stem) || stem.strip_suffix('n').is_some_and(is_function))
        }
        None => word.chars().count() < MIN_CONTENT_LETTERS || FUNCTION_WORDS.contains(&word),
    }
}

fn content(text: &str) -> Vec<String> {
    spoken(text)
        .iter()
        .filter(|word| !is_function(word))
        .map(|word| joined(word))
        .collect()
}

fn is_subsequence(short: &str, long: &str) -> bool {
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|l| l == c))
}

fn spells_out(note: &str, word: &str) -> bool {
    note.chars().next() == word.chars().next()
        && note.chars().count() >= MIN_SPELLED_LETTERS
        && word.chars().count() <= note.chars().count() * MAX_STRETCH
        && is_subsequence(note, word)
}

fn is_stem(short: &str, long: &str) -> bool {
    short.chars().count() >= MIN_STEM_LETTERS
        && long.starts_with(short)
        && long.chars().count() - short.chars().count() <= MAX_STEM_CUT
}

fn counterpart(note: &str, written: &str) -> bool {
    note == written || spells_out(note, written) || is_stem(written, note)
}

struct Term {
    word: String,
    spelled: Option<Vec<String>>,
}

impl Term {
    fn is_kept(&self, written: &[String]) -> bool {
        let found = |word: &String| written.iter().any(|w| counterpart(word, w));
        match &self.spelled {
            Some(spelled) => written.contains(&self.word) || spelled.iter().all(found),
            None => found(&self.word),
        }
    }

    fn allows(&self, written: &str) -> bool {
        match &self.spelled {
            Some(spelled) => {
                self.word == written || spelled.iter().any(|long| counterpart(long, written))
            }
            None => counterpart(&self.word, written),
        }
    }
}

fn terms(note: &str) -> Vec<Term> {
    spoken(note)
        .iter()
        .filter(|word| !is_function(word))
        .map(|word| joined(word))
        .map(|word| Term {
            spelled: abbreviation(&word).map(content),
            word,
        })
        .collect()
}

pub(crate) fn adds_nothing(note: &str, expansion: &str) -> bool {
    let (kept, written) = (numbers(note), numbers(expansion));
    let terms = terms(note);
    let every_word = letters(expansion);
    let new_words = content(expansion);
    kept.iter().all(|n| written.contains(n))
        && written.iter().all(|n| kept.contains(n))
        && terms.iter().all(|term| term.is_kept(&every_word))
        && new_words
            .iter()
            .all(|word| terms.iter().any(|term| term.allows(word)))
}
