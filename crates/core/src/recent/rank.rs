use std::time::Instant;

use unicode_segmentation::UnicodeSegmentation;

use super::recall::{Pick, Recalled, Source};
use super::store::{Recent, Snippet, Window};
use crate::context::nearby::{plain, repeats};
use crate::style::spaces_words;
use crate::text::{open_sentence, split_partial, tail_chars};
use crate::{Config, FieldSnapshot};

const K1: f32 = 1.2;
const B: f32 = 0.75;
const MIN_SCORE: f32 = 3.0;
const SENTENCE_WEIGHT: f32 = 2.0;
const SECOND_PICK_SHARE: f32 = 0.5;
const MAX_PICKS: usize = 2;
const MAX_QUERY_TERMS: usize = 64;
const QUERY_CHARS: usize = 300;
const MIN_TERM_CHARS: usize = 4;
const MIN_MATCHES: usize = 2;
const MIN_CORPUS: usize = 8;
const MIN_NUMBER_CHARS: usize = 2;
const MIN_UNSPACED_MATCHES: usize = 3;

pub(super) fn terms(text: &str) -> impl Iterator<Item = String> + '_ {
    text.unicode_words().map(str::to_lowercase)
}

pub(super) fn eligible(term: &str) -> bool {
    let length = term.chars().count();
    length >= MIN_TERM_CHARS
        || (length >= MIN_NUMBER_CHARS && term.chars().any(char::is_numeric))
        || !spaces_words(term)
}

fn query_of(field: &FieldSnapshot) -> Vec<(String, f32)> {
    let before = tail_chars(&field.before, QUERY_CHARS);
    let sentence = split_partial(open_sentence(&field.before)).0;
    let sources = [
        (sentence, SENTENCE_WEIGHT),
        (split_partial(before).0, 1.0),
        (&field.window_title, 1.0),
    ];
    let lines = field.nearby.lines().map(|line| (line, 1.0));
    let mut query: Vec<(String, f32)> = Vec::new();
    for (text, weight) in sources.into_iter().chain(lines) {
        for term in terms(text).filter(|term| eligible(term)) {
            if query.len() >= MAX_QUERY_TERMS {
                return query;
            }
            if query.iter().all(|(known, _)| *known != term) {
                query.push((term, weight));
            }
        }
    }
    query
}

fn idf(documents: usize, containing: usize) -> f32 {
    let (n, df) = (documents as f32, containing as f32);
    (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
}

fn saturate(frequency: u16, length: usize, average: f32) -> f32 {
    let frequency = f32::from(frequency);
    let norm = 1.0 - B + B * length as f32 / average.max(1.0);
    frequency * (K1 + 1.0) / (frequency + K1 * norm)
}

fn is_own(config: &Config, window: &Window, field: &FieldSnapshot) -> bool {
    config.apps.same_app(&window.app, &field.app) && window.title == field.window_title
}

struct Vetoes {
    tail: String,
    lines: Vec<String>,
    title: String,
}

impl Vetoes {
    fn of(field: &FieldSnapshot) -> Self {
        Self {
            tail: plain(&field.before).to_lowercase(),
            lines: field
                .nearby
                .lines()
                .map(|line| plain(line).to_lowercase())
                .collect(),
            title: plain(&field.window_title).to_lowercase(),
        }
    }

    fn rejects(&self, snippet: &str) -> bool {
        let folded = snippet.to_lowercase();
        repeats(&self.tail, &folded)
            || repeats(&self.title, &folded)
            || self.lines.iter().any(|line| repeats(line, &folded))
    }
}

struct Candidate<'a> {
    score: f32,
    window: &'a Window,
    snippet: &'a Snippet,
}

struct Term {
    text: String,
    weight: f32,
    idf: f32,
}

fn weigh(query: Vec<(String, f32)>, documents: &[(&Window, &Snippet)]) -> Vec<Term> {
    let total = documents.len().max(MIN_CORPUS);
    query
        .into_iter()
        .map(|(text, weight)| {
            let containing = documents
                .iter()
                .filter(|(_, snippet)| snippet.tf.contains_key(&text))
                .count();
            Term {
                idf: idf(total, containing),
                text,
                weight,
            }
        })
        .collect()
}

fn matched_enough(snippet: &Snippet, terms: &[Term]) -> bool {
    let matched: Vec<&str> = terms
        .iter()
        .filter(|term| snippet.tf.contains_key(&term.text))
        .map(|term| term.text.as_str())
        .collect();
    let needed = if matched.iter().all(|term| !spaces_words(term)) {
        MIN_UNSPACED_MATCHES
    } else {
        MIN_MATCHES
    };
    matched.len() >= needed
}

fn score_of(snippet: &Snippet, terms: &[Term], average: f32) -> f32 {
    terms
        .iter()
        .filter_map(|term| {
            snippet.tf.get(&term.text).map(|frequency| {
                term.weight * term.idf * saturate(*frequency, snippet.len, average)
            })
        })
        .sum()
}

pub(super) fn select(
    recent: &Recent,
    field: &FieldSnapshot,
    config: &Config,
    now: Instant,
) -> Recalled {
    let documents: Vec<(&Window, &Snippet)> = recent
        .live(now)
        .filter(|window| !is_own(config, window, field))
        .flat_map(|window| window.snippets.iter().map(move |snippet| (window, snippet)))
        .collect();
    let query = query_of(field);
    if query.is_empty() || documents.is_empty() {
        return Recalled::default();
    }
    let average =
        documents.iter().map(|(_, s)| s.len).sum::<usize>() as f32 / documents.len() as f32;
    let terms = weigh(query, &documents);
    let vetoes = Vetoes::of(field);
    let mut scored: Vec<Candidate> = documents
        .into_iter()
        .filter_map(|(window, snippet)| {
            let score = score_of(snippet, &terms, average);
            let kept = score >= MIN_SCORE
                && matched_enough(snippet, &terms)
                && !vetoes.rejects(&snippet.text);
            kept.then_some(Candidate {
                score,
                window,
                snippet,
            })
        })
        .collect();
    scored.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(b.window.at.cmp(&a.window.at))
    });
    let best = scored.first().map_or(0.0, |top| top.score);
    let picks: Vec<Pick> = scored
        .into_iter()
        .filter(|candidate| candidate.score >= best * SECOND_PICK_SHARE)
        .take(MAX_PICKS)
        .map(|candidate| Pick {
            text: candidate.snippet.text.clone(),
            source: Source {
                app: candidate.window.app.clone(),
                title: candidate.window.title.clone(),
            },
            at: candidate.window.at,
        })
        .collect();
    Recalled::new(picks)
}
