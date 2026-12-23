mod parse;
mod words;

use unicode_segmentation::UnicodeSegmentation;

use crate::text::LINE_BREAKS;
use parse::{Kind, Slot, Token, scan, tokenize};
use words::{is_anchor, is_veto, is_zone};

const MIN_ANCHORS: usize = 2;
const LONG_ANCHOR_CHARS: usize = 6;
const MAX_CLAUSE_TOKENS: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fix {
    pub(crate) word: String,
    pub(crate) replacement: String,
    pub(crate) source: usize,
}

struct Clause {
    tokens: Vec<Token>,
    slots: Vec<Slot>,
}

impl Clause {
    fn of(text: &str) -> Option<Self> {
        let tokens = tokenize(text);
        if tokens.is_empty() || tokens.len() > MAX_CLAUSE_TOKENS {
            return None;
        }
        let slots = scan(text, &tokens);
        if is_hedged(&tokens, &slots) {
            return None;
        }
        Some(Self { tokens, slots })
    }

    fn anchors(&self) -> Vec<String> {
        let mut anchors: Vec<String> = self
            .tokens
            .iter()
            .filter(|token| token.is_word())
            .map(|token| token.lower())
            .filter(|word| is_anchor(word))
            .collect();
        anchors.sort();
        anchors.dedup();
        anchors
    }

    fn only(&self, wanted: &Slot) -> Option<&Slot> {
        let mut same = self.slots.iter().filter(|slot| slot.kind == wanted.kind);
        let found = same.next()?;
        same.next().is_none().then_some(found)
    }
}

fn is_month_name(token: &Token, slots: &[Slot]) -> bool {
    token.text.chars().next().is_some_and(char::is_uppercase)
        && slots.iter().any(|slot| {
            slot.kind == Kind::Date && slot.start <= token.start && token.end <= slot.end
        })
}

fn is_hedged(tokens: &[Token], slots: &[Slot]) -> bool {
    tokens.iter().any(|token| {
        if token.is_word() {
            let word = token.lower();
            (is_veto(&word) && !(word == "may" && is_month_name(token, slots)))
                || is_zone(&token.text)
        } else {
            matches!(token.text.as_str(), "?" | "~" | "\"" | "`" | "\u{201C}")
        }
    })
}

fn shares_context(typed: &Clause, evidence: &Clause) -> bool {
    let theirs = evidence.anchors();
    let shared: Vec<String> = typed
        .anchors()
        .into_iter()
        .filter(|word| theirs.contains(word))
        .collect();
    shared.len() >= MIN_ANCHORS
        && shared
            .iter()
            .any(|word| word.chars().count() >= LONG_ANCHOR_CHARS)
}

fn current_clause(before: &str) -> &str {
    let open = crate::text::open_sentence(before);
    open.rsplit(LINE_BREAKS).next().unwrap_or_default()
}

fn sentences(evidence: &str) -> impl Iterator<Item = &str> {
    evidence
        .split(LINE_BREAKS)
        .flat_map(UnicodeSegmentation::unicode_sentences)
}

pub(crate) struct Typed {
    clause: Clause,
    ending: Slot,
}

impl Typed {
    pub(crate) fn of(before: &str) -> Option<Self> {
        let clause = current_clause(before);
        let clause = clause.trim_end();
        let typed = Clause::of(clause)?;
        let ending = typed.slots.last().filter(|slot| slot.end == clause.len())?;
        let wanted = typed.only(ending)?;
        if wanted != ending || ending.opens_a_range(&typed.tokens) {
            return None;
        }
        let ending = ending.clone();
        Some(Self {
            clause: typed,
            ending,
        })
    }

    pub(crate) fn is_dated(&self) -> bool {
        matches!(self.ending.kind, Kind::Weekday | Kind::Date | Kind::Time)
    }

    pub(crate) fn contradiction(&self, evidence: &[&str], boundary: &str) -> Option<Fix> {
        let ending = &self.ending;
        let mut verdict: Option<Fix> = None;
        for (source, line) in evidence.iter().enumerate() {
            for sentence in sentences(line) {
                let Some(theirs) = Clause::of(sentence) else {
                    continue;
                };
                if !shares_context(&self.clause, &theirs) {
                    continue;
                }
                let Some(slot) = theirs.only(ending) else {
                    continue;
                };
                if !slot.comparable(ending) {
                    continue;
                }
                if slot.extends(ending, boundary) {
                    return None;
                }
                if slot.agrees(ending) {
                    return None;
                }
                let replacement = slot.text.clone();
                match &verdict {
                    Some(known) if known.replacement != replacement => return None,
                    Some(_) => {}
                    None => {
                        verdict = Some(Fix {
                            word: ending.text.clone(),
                            replacement,
                            source,
                        });
                    }
                }
            }
        }
        verdict
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moment {
    Weekday(u32),
    Date {
        month: u32,
        day: u32,
        year: Option<u32>,
    },
    Clock(u32),
}

pub(crate) fn moments(text: &str) -> Vec<(usize, Moment)> {
    let tokens = tokenize(text);
    scan(text, &tokens)
        .iter()
        .filter_map(|slot| {
            let moment = match slot.kind {
                Kind::Weekday => Moment::Weekday(slot.key.parse().ok()?),
                Kind::Time => Moment::Clock(slot.key.parse().ok()?),
                Kind::Date => {
                    let (month, day) = slot.key.split_once('-')?;
                    Moment::Date {
                        month: month.parse().ok()?,
                        day: day.parse().ok()?,
                        year: slot.year,
                    }
                }
                _ => return None,
            };
            Some((slot.start, moment))
        })
        .collect()
}
