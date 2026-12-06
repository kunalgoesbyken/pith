use std::collections::HashSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use unicode_segmentation::UnicodeSegmentation;

use super::fuse::{fuse, semantic_query};
use super::recall::{Pick, Recalled, Remembered, Source};
use super::store::{Recent, Snippet, Window};
use crate::context::nearby::{plain, repeats};
use crate::style::spaces_words;
use crate::text::{open_sentence, split_partial, tail_chars};
use crate::{Config, FieldSnapshot};
use crate::{Memory, Profile};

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
const MEMORY_MIN_MATCHES: usize = 4;
const MIN_CORPUS: usize = 20;
const COMMON_SHARE: f32 = 0.10;
const RARE_SHARE: f32 = 0.05;
const MIN_NUMBER_CHARS: usize = 2;
const MIN_CARRIER_CHARS: usize = 6;
const SIMILARITY_BAR: f32 = 0.45;
const SEMANTIC_LIMIT: usize = 3;
const RECENCY_WEIGHT: f32 = 0.1;
const SAME_APP_WEIGHT: f32 = 0.1;
const HALF_LIFE_SECS: f32 = 7.0 * 24.0 * 60.0 * 60.0;

fn is_lone_ideograph(word: &str) -> bool {
    word.chars().count() == 1 && !spaces_words(word)
}

pub(super) fn terms(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut previous: Option<(usize, String)> = None;
    for (start, word) in text.unicode_word_indices() {
        let lowered = word.to_lowercase();
        if is_lone_ideograph(&lowered) {
            if let Some((end, before)) = &previous
                && *end == start
            {
                terms.push(format!("{before}{lowered}"));
            }
            previous = Some((start + word.len(), lowered));
        } else {
            previous = None;
            terms.push(lowered);
        }
    }
    terms
}

fn has_digit(term: &str) -> bool {
    term.chars().any(char::is_numeric)
}

pub(super) fn eligible(term: &str) -> bool {
    let length = term.chars().count();
    length >= MIN_TERM_CHARS
        || (length >= MIN_NUMBER_CHARS && has_digit(term))
        || !spaces_words(term)
}

fn has_substance(term: &str) -> bool {
    term.chars().count() >= MIN_CARRIER_CHARS || has_digit(term) || !spaces_words(term)
}

fn containing(documents: &[(&Window, &Snippet)], term: &str) -> usize {
    documents
        .iter()
        .filter(|(_, snippet)| snippet.tf.contains_key(term))
        .count()
}

fn corpus_size(documents: &[(&Window, &Snippet)]) -> usize {
    documents.len().max(MIN_CORPUS)
}

fn share(documents: &[(&Window, &Snippet)], term: &str) -> f32 {
    containing(documents, term) as f32 / corpus_size(documents) as f32
}

fn carries(window: &Window, term: &str) -> bool {
    if window.is_standing() {
        eligible(term)
    } else {
        has_substance(term)
    }
}

pub(super) fn distinctive(
    window: &Window,
    snippet: &Snippet,
    documents: &[(&Window, &Snippet)],
) -> HashSet<String> {
    snippet
        .tf
        .keys()
        .filter(|term| carries(window, term) && share(documents, term) <= COMMON_SHARE)
        .cloned()
        .collect()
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
        for term in terms(text).into_iter().filter(|term| eligible(term)) {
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
    config.apps.same_app(&window.app, &field.app) && window.title == field.window_key
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub(super) fn boost(window: &Window, field: &FieldSnapshot, config: &Config, now: u64) -> f32 {
    let Some(noted) = window.noted else {
        return 1.0;
    };
    let age = now.saturating_sub(noted) as f32;
    let recency = RECENCY_WEIGHT * 0.5f32.powf(age / HALF_LIFE_SECS);
    let same_app = if config.apps.same_app(&window.app, &field.app) {
        SAME_APP_WEIGHT
    } else {
        0.0
    };
    1.0 + recency + same_app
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

#[derive(Clone, Copy)]
pub(super) struct Candidate<'a> {
    pub(super) score: f32,
    pub(super) window: &'a Window,
    pub(super) snippet: &'a Snippet,
}

struct Term {
    text: String,
    weight: f32,
    idf: f32,
    rare: bool,
}

fn weigh(query: Vec<(String, f32)>, documents: &[(&Window, &Snippet)]) -> Vec<Term> {
    let total = corpus_size(documents);
    query
        .into_iter()
        .filter_map(|(text, weight)| {
            let found = containing(documents, &text);
            let share = found as f32 / total as f32;
            (found > 0 && share <= COMMON_SHARE).then(|| Term {
                idf: idf(total, found),
                rare: share <= RARE_SHARE,
                text,
                weight,
            })
        })
        .collect()
}

fn covers_every_eligible_word(snippet: &Snippet, matched: &[&Term]) -> bool {
    snippet
        .tf
        .keys()
        .filter(|term| eligible(term))
        .all(|term| matched.iter().any(|found| found.text == *term))
}

fn carries_match(window: &Window, snippet: &Snippet, matched: &[&Term]) -> bool {
    let whole = window.is_standing() && covers_every_eligible_word(snippet, matched);
    matched
        .iter()
        .any(|term| term.rare && (whole || has_substance(&term.text)))
}

fn matched_enough(window: &Window, snippet: &Snippet, terms: &[Term]) -> bool {
    let needed = if window.noted.is_some() {
        MEMORY_MIN_MATCHES
    } else {
        MIN_MATCHES
    };
    let matched: Vec<&Term> = terms
        .iter()
        .filter(|term| snippet.tf.contains_key(&term.text))
        .collect();
    matched.len() >= needed && carries_match(window, snippet, &matched)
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
    (recent, about, memory): (&Recent, &Profile, &Memory),
    field: &FieldSnapshot,
    config: &Config,
    now: Instant,
) -> Recalled {
    let recent = config
        .uses_recent()
        .then(|| recent.live(now))
        .into_iter()
        .flatten();
    let standing = config.uses_about().then(|| about.window()).into_iter();
    let recalls = config.uses_memory() && config.uses_memory_in(&field.app);
    let remembered = recalls.then(|| memory.windows()).into_iter().flatten();
    let connected = config
        .uses_memory_in(&field.app)
        .then(|| memory.connected(config))
        .into_iter()
        .flatten();
    let documents: Vec<(&Window, &Snippet)> = recent
        .chain(standing)
        .chain(remembered)
        .chain(connected)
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
    let clock = unix_now();
    let mut scored: Vec<Candidate> = documents
        .iter()
        .filter_map(|&(window, snippet)| {
            let score = score_of(snippet, &terms, average);
            let kept = score >= MIN_SCORE
                && matched_enough(window, snippet, &terms)
                && !vetoes.rejects(&snippet.text);
            kept.then(|| Candidate {
                score: score * boost(window, field, config, clock),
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
    let near = (recalls && config.uses_meaning())
        .then(|| semantic_query(field))
        .flatten()
        .and_then(|text| memory.embed(&text))
        .map(|vector| memory.nearest(&vector, SIMILARITY_BAR, SEMANTIC_LIMIT))
        .unwrap_or_default();
    let semantic: Vec<Candidate> = near
        .into_iter()
        .filter_map(|(window, score)| {
            let snippet = window.snippets.first()?;
            let kept = !is_own(config, window, field) && !vetoes.rejects(&snippet.text);
            kept.then(|| Candidate {
                score: score * boost(window, field, config, clock),
                window,
                snippet,
            })
        })
        .collect();
    let scored = fuse(scored, semantic);
    let best = scored.first().map_or(0.0, |top| top.score);
    let picks: Vec<Pick> = scored
        .into_iter()
        .filter(|candidate| candidate.score >= best * SECOND_PICK_SHARE)
        .take(MAX_PICKS)
        .map(|candidate| {
            let name = config.apps.display_name(&candidate.window.app);
            Pick {
                text: candidate.snippet.text.clone(),
                distinctive: distinctive(candidate.window, candidate.snippet, &documents),
                item: candidate.window.noted.map(|_| Remembered {
                    text: candidate.snippet.text.clone(),
                    app: candidate.window.app.clone(),
                    name: name.clone(),
                }),
                source: Source {
                    name,
                    title: candidate.window.title.clone(),
                },
                at: candidate.window.at,
            }
        })
        .collect();
    Recalled::new(picks)
}
