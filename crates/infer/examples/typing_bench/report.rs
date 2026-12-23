use std::collections::BTreeMap;

use pith_core::{
    After, Completion, Config, Gate, LINE_BREAKS, Primer, TabAccepts, exceeds_words, next_phrase,
    next_word, split_partial, suggestion,
};

pub const MISS_TOKENS: usize = 16;

#[derive(Clone, Copy)]
pub struct Retrieval {
    pub micros: f64,
    pub picked: usize,
}

#[derive(Clone)]
pub struct Prompt {
    pub text: String,
    pub tokens: usize,
    pub estimate: usize,
    pub retrieval: Retrieval,
}

pub struct Record {
    pub sample: String,
    pub position: usize,
    pub before: String,
    pub after: After,
    pub rest: String,
    pub completion: Completion,
    pub ms: f64,
    pub evaluated: usize,
    pub prompt: Prompt,
    pub primer: Primer,
}

#[derive(Clone, Copy, Default)]
pub struct Tab {
    pub presses: usize,
    pub right: usize,
    pub wrong: usize,
}

pub struct Shown {
    pub text: String,
    pub common: usize,
    pub accepted: usize,
    pub tab: Tab,
}

impl Shown {
    pub fn new(text: String, rest: &str, span: TabAccepts) -> Self {
        let common = text
            .chars()
            .zip(rest.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let accepted = accepted_chars(&text, rest);
        let tab = tab_run(&text, rest, span);
        Self {
            text,
            common,
            accepted,
            tab,
        }
    }

    pub fn resume_after(&self) -> usize {
        (self.common + 1).min(self.text.chars().count())
    }

    pub fn exact(&self) -> bool {
        self.common == self.text.chars().count()
    }

    pub fn wrong(&self) -> bool {
        self.common == 0
    }
}

fn first_word_right(suggestion: &str, rest: &str) -> bool {
    let word = next_word(suggestion);
    !word.trim().is_empty() && rest.starts_with(word)
}

fn accepted_chars(suggestion: &str, rest: &str) -> usize {
    let mut taken = 0;
    loop {
        let word = next_word(&suggestion[taken..]);
        if word.is_empty() || !rest[taken..].starts_with(word) {
            return suggestion[..taken].chars().count();
        }
        taken += word.len();
    }
}

fn tab_run(text: &str, rest: &str, span: TabAccepts) -> Tab {
    let mut run = Tab::default();
    let (mut left, mut ahead) = (text, rest);
    while !left.is_empty() && first_word_right(left, ahead) {
        let unit = match span {
            TabAccepts::Phrase => next_phrase(left),
            TabAccepts::All => left,
        };
        let common = unit
            .chars()
            .zip(ahead.chars())
            .take_while(|(a, b)| a == b)
            .count();
        run.presses += 1;
        run.right += common;
        let length = unit.chars().count();
        if common < length {
            run.wrong += length - common;
            break;
        }
        (left, ahead) = (&left[unit.len()..], &ahead[unit.len()..]);
    }
    run
}

pub fn show(record: &Record, config: &Config) -> Option<Shown> {
    let text = suggestion(
        &record.completion,
        &record.before,
        &record.after,
        config,
        Gate::Auto {
            ignored_in_a_row: 0,
        },
        &record.prompt.text,
    )?;
    Some(Shown::new(text, &record.rest, config.tab_accepts))
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}')
}

fn boundaries(text: &str) -> Vec<usize> {
    let mut previous: Option<char> = None;
    let mut found = Vec::new();
    for (index, c) in text.char_indices() {
        if previous.is_none_or(|p| p.is_whitespace() || is_cjk(p) || is_cjk(c)) {
            found.push(index);
        }
        previous = Some(c);
    }
    found
}

pub fn clashes(suggestion: &str, after: &After) -> bool {
    let line = after.text().split(LINE_BREAKS).next().unwrap_or_default();
    let head = line.trim_start().to_lowercase();
    let text = suggestion.trim().to_lowercase();
    if head.is_empty() || text.is_empty() {
        return false;
    }
    let key: String = match head.chars().next() {
        Some(c) if is_cjk(c) => head.chars().take(2).collect(),
        _ => head
            .split(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or_default()
            .to_string(),
    };
    boundaries(&text).into_iter().any(|at| {
        let tail = &text[at..];
        let runs_in = at > 0
            && key.chars().count() >= 2
            && tail.starts_with(&key)
            && tail[key.len()..]
                .chars()
                .next()
                .is_none_or(|c| is_cjk(c) || !c.is_alphanumeric());
        head.starts_with(tail) || runs_in
    })
}

fn copies(suggestion: &str, primer: &Primer) -> bool {
    let text = suggestion.trim();
    exceeds_words(text, 1) && primer.lines().iter().any(|line| line.contains(text))
}

fn at_word_start(before: &str) -> bool {
    !before.is_empty() && split_partial(before).1.trim().is_empty()
}

#[derive(Clone, Copy)]
enum Position {
    Start,
    Finished,
    Mid,
}

const POSITIONS: [(Position, &str); 3] = [
    (Position::Start, "word start"),
    (Position::Finished, "word finished"),
    (Position::Mid, "mid-word"),
];

fn position_of(before: &str, completion: &str) -> Position {
    if split_partial(before).1.trim().is_empty() {
        Position::Start
    } else if completion.starts_with(char::is_whitespace) {
        Position::Finished
    } else {
        Position::Mid
    }
}

#[derive(Clone, Copy, Default)]
struct Precision {
    requests: usize,
    shown: usize,
    right: usize,
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

fn ratio(part: usize, total: usize) -> f64 {
    100.0 * part as f64 / total.max(1) as f64
}

#[derive(Default)]
pub struct Stats {
    ms: Vec<f64>,
    evaluated: Vec<f64>,
    tokens: Vec<f64>,
    after_backspace: Vec<f64>,
    pub misses: Vec<(usize, usize)>,
    word_hits: usize,
    word_total: usize,
    saved: usize,
    presses: usize,
    inserted_wrong: usize,
    chars: usize,
    requests: usize,
    shown: usize,
    exact: usize,
    partial: usize,
    wrong: usize,
    word_wrong: usize,
    held: usize,
    clashed: usize,
    raw_shown: usize,
    raw_clashed: usize,
    copied: usize,
    prompts: usize,
    undercounts: usize,
    tightest: Option<f64>,
    retrieve: Vec<f64>,
    retrieve_empty: Vec<f64>,
    prompt_tokens: Vec<f64>,
    recalled: usize,
    by_stop: BTreeMap<String, (usize, usize)>,
    positions: [Precision; POSITIONS.len()],
}

impl Stats {
    pub fn latency_only(&mut self, record: &Record) {
        self.ms.push(record.ms);
        self.evaluated.push(record.evaluated as f64);
        self.tokens.push(record.completion.tokens as f64);
        self.prompts += 1;
        self.retrieve.push(record.prompt.retrieval.micros);
        if record.prompt.retrieval.picked == 0 {
            self.retrieve_empty.push(record.prompt.retrieval.micros);
        }
        self.prompt_tokens.push(record.prompt.tokens as f64);
        self.recalled += usize::from(record.prompt.retrieval.picked > 0);
        self.undercounts += usize::from(record.prompt.estimate < record.prompt.tokens);
        let margin = record.prompt.estimate as f64 / record.prompt.tokens.max(1) as f64;
        self.tightest = Some(
            self.tightest
                .map_or(margin, |tightest| tightest.min(margin)),
        );
    }

    pub fn after_backspace(&mut self, record: &Record) {
        self.after_backspace.push(record.evaluated as f64);
    }

    pub fn record(&mut self, record: &Record, shown: Option<&Shown>, taken: Tab, config: &Config) {
        self.latency_only(record);
        self.requests += 1;
        let precision =
            &mut self.positions[position_of(&record.before, &record.completion.text) as usize];
        precision.requests += 1;
        self.saved += taken.right;
        self.presses += taken.presses;
        self.inserted_wrong += taken.wrong;
        let stop = self.by_stop.entry(format!("{:?}", record.completion.stop));
        let (produced, displayed) = stop.or_default();
        *produced += 1;
        *displayed += usize::from(shown.is_some());
        if record.evaluated > MISS_TOKENS {
            self.misses.push((record.position, record.evaluated));
        }
        if at_word_start(&record.before) {
            self.word_total += 1;
            let wanted = next_word(&record.rest).trim();
            let hit =
                shown.is_some_and(|s| !wanted.is_empty() && next_word(&s.text).trim() == wanted);
            self.word_hits += usize::from(hit);
        }
        let unconstrained = suggestion(
            &record.completion,
            &record.before,
            &After::default(),
            config,
            Gate::Auto {
                ignored_in_a_row: 0,
            },
            &record.prompt.text,
        );
        if let Some(raw) = unconstrained
            .as_ref()
            .filter(|_| !record.after.text().is_empty())
        {
            self.raw_shown += 1;
            self.raw_clashed += usize::from(clashes(raw, &record.after));
        }
        let Some(shown) = shown else {
            self.held += usize::from(!record.after.text().is_empty() && unconstrained.is_some());
            return;
        };
        self.shown += 1;
        self.clashed += usize::from(clashes(&shown.text, &record.after));
        let right = first_word_right(&shown.text, &record.rest);
        self.word_wrong += usize::from(!right);
        precision.shown += 1;
        precision.right += usize::from(right);
        self.copied += usize::from(copies(&shown.text, &record.primer));
        if shown.wrong() {
            self.wrong += 1;
        } else if shown.exact() {
            self.exact += 1;
        } else {
            self.partial += 1;
        }
    }

    pub fn add_chars(&mut self, chars: usize) {
        self.chars += chars;
    }

    pub fn merge(&mut self, other: &Stats) {
        self.ms.extend(&other.ms);
        self.evaluated.extend(&other.evaluated);
        self.tokens.extend(&other.tokens);
        self.after_backspace.extend(&other.after_backspace);
        self.word_hits += other.word_hits;
        self.word_total += other.word_total;
        self.saved += other.saved;
        self.presses += other.presses;
        self.inserted_wrong += other.inserted_wrong;
        self.chars += other.chars;
        self.requests += other.requests;
        self.shown += other.shown;
        self.exact += other.exact;
        self.partial += other.partial;
        self.wrong += other.wrong;
        self.word_wrong += other.word_wrong;
        self.held += other.held;
        self.clashed += other.clashed;
        self.raw_shown += other.raw_shown;
        self.raw_clashed += other.raw_clashed;
        self.copied += other.copied;
        self.prompts += other.prompts;
        self.retrieve.extend(&other.retrieve);
        self.retrieve_empty.extend(&other.retrieve_empty);
        self.prompt_tokens.extend(&other.prompt_tokens);
        self.recalled += other.recalled;
        self.undercounts += other.undercounts;
        for (mine, theirs) in self.positions.iter_mut().zip(&other.positions) {
            mine.requests += theirs.requests;
            mine.shown += theirs.shown;
            mine.right += theirs.right;
        }
        for (stop, (produced, displayed)) in &other.by_stop {
            let entry = self.by_stop.entry(stop.clone()).or_default();
            entry.0 += produced;
            entry.1 += displayed;
        }
        self.tightest = match (self.tightest, other.tightest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}

pub fn print_header() {
    println!(
        "{:<14} {:>4} {:>11} {:>7} {:>6} {:>6} {:>7} {:>6} {:>6} {:>7} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>6} {:>5} {:>5} {:>6}",
        "sample",
        "req",
        "word hit",
        "saved%",
        "shown",
        "exact",
        "partial",
        "wrong",
        "wrong%",
        "1stword%",
        "held",
        "p50",
        "p90",
        "tok",
        "evp50",
        "evp90",
        "evmax",
        "miss",
        "bksp",
        "copied",
        "press",
        "bad",
        "net%"
    );
}

pub fn print_row(name: &str, stats: &Stats) {
    println!(
        "{:<14} {:>4} {:>4}/{:<4}{:>2.0}% {:>6.1} {:>6} {:>6} {:>7} {:>6} {:>6.1} {:>7.1} {:>5} {:>5.0} {:>5.0} {:>5.1} {:>5.0} {:>5.0} {:>5.0} {:>5} {:>5.0} {:>6} {:>5} {:>5} {:>6.1}",
        name,
        stats.requests,
        stats.word_hits,
        stats.word_total,
        ratio(stats.word_hits, stats.word_total),
        ratio(stats.saved, stats.chars),
        stats.shown,
        stats.exact,
        stats.partial,
        stats.wrong,
        ratio(stats.wrong, stats.shown),
        ratio(stats.word_wrong, stats.shown),
        stats.held,
        percentile(&stats.ms, 0.5),
        percentile(&stats.ms, 0.9),
        mean(&stats.tokens),
        percentile(&stats.evaluated, 0.5),
        percentile(&stats.evaluated, 0.9),
        percentile(&stats.evaluated, 1.0),
        stats.misses.len(),
        percentile(&stats.after_backspace, 0.5),
        stats.copied,
        stats.presses,
        stats.inserted_wrong,
        ratio(
            stats
                .saved
                .saturating_sub(stats.presses + stats.inserted_wrong),
            stats.chars
        ),
    );
}

pub fn print_edit_header() {
    println!(
        "{:<14} {:>4} {:>6} {:>7} {:>9} {:>8} {:>7} {:>6} {:>9} {:>6} {:>6}",
        "edit",
        "req",
        "shown",
        "shown%",
        "1stword%",
        "saved%",
        "net%",
        "clash%",
        "rawclash%",
        "p50",
        "p90"
    );
}

pub fn print_edit_row(name: &str, stats: &Stats) {
    println!(
        "{:<14} {:>4} {:>6} {:>7.1} {:>9.1} {:>8.1} {:>7.1} {:>6.1} {:>9.1} {:>6.0} {:>6.0}",
        name,
        stats.requests,
        stats.shown,
        ratio(stats.shown, stats.requests),
        100.0 - ratio(stats.word_wrong, stats.shown),
        ratio(stats.saved, stats.chars),
        ratio(
            stats
                .saved
                .saturating_sub(stats.presses + stats.inserted_wrong),
            stats.chars
        ),
        ratio(stats.clashed, stats.shown),
        ratio(stats.raw_clashed, stats.raw_shown),
        percentile(&stats.ms, 0.5),
        percentile(&stats.ms, 0.9),
    );
}

pub fn print_recall(name: &str, stats: &Stats) {
    println!(
        "recall {name}: recalled in {} of {} prompts, retrieval p50 {:.0} us p90 {:.0} us (nothing recalled: p50 {:.0} us p90 {:.0} us over {}), prompt tokens p50 {:.0} p90 {:.0}",
        stats.recalled,
        stats.prompts,
        percentile(&stats.retrieve, 0.5),
        percentile(&stats.retrieve, 0.9),
        percentile(&stats.retrieve_empty, 0.5),
        percentile(&stats.retrieve_empty, 0.9),
        stats.retrieve_empty.len(),
        percentile(&stats.prompt_tokens, 0.5),
        percentile(&stats.prompt_tokens, 0.9),
    );
}

pub fn print_stops(name: &str, stats: &Stats) {
    println!("stop reasons [{name}] (produced / shown):");
    for (stop, (produced, displayed)) in &stats.by_stop {
        println!("  {stop:<14} {produced:>5} / {displayed:<5}");
    }
}

pub fn print_positions(name: &str, stats: &Stats) {
    println!("first word by position [{name}] (requests / shown / first word right):");
    for (position, label) in POSITIONS {
        let precision = stats.positions[position as usize];
        println!(
            "  {label:<14} {:>5} / {:>5} / {:>5.1}%",
            precision.requests,
            precision.shown,
            ratio(precision.right, precision.shown)
        );
    }
}

pub fn print_estimator(name: &str, stats: &Stats) {
    println!(
        "estimator {name}: {} prompts, {} undercounted, tightest estimate/actual {:.2}",
        stats.prompts,
        stats.undercounts,
        stats.tightest.unwrap_or_default()
    );
}

const FIRST_THRESHOLDS: [f32; 9] = [-3.0, -2.5, -2.0, -1.5, -1.2, -1.0, -0.8, -0.6, -0.4];
const WORD_LIMITS: [usize; 7] = [2, 3, 4, 6, 8, 12, 16];

#[derive(Default)]
struct Tally {
    shown: usize,
    wrong: usize,
    word_right: usize,
    stray: usize,
    saved: usize,
    shown_chars: usize,
}

impl Tally {
    fn add(&mut self, shown: &Shown, rest: &str) {
        self.shown += 1;
        self.wrong += usize::from(shown.wrong());
        self.word_right += usize::from(first_word_right(&shown.text, rest));
        self.stray += usize::from(shown.accepted < shown.text.chars().count());
        self.saved += shown.accepted;
        self.shown_chars += shown.text.chars().count();
    }
}

fn sweep_row(label: String, records: &[Record], config: &Config) {
    let (mut all, mut start, mut middle) = (Tally::default(), Tally::default(), Tally::default());
    for record in records {
        let Some(shown) = show(record, config) else {
            continue;
        };
        all.add(&shown, &record.rest);
        let part = if split_partial(&record.before).1.trim().is_empty() {
            &mut start
        } else {
            &mut middle
        };
        part.add(&shown, &record.rest);
    }
    println!(
        "{label:<20} shown {:>4} wrong% {:>5.1} stray% {:>5.1} word-right% {:>5.1} saved/req {:>5.2} saved/shown {:>5.1}% | start {:>4} {:>5.1}% | mid {:>4} {:>5.1}%",
        all.shown,
        ratio(all.wrong, all.shown),
        ratio(all.stray, all.shown),
        ratio(all.word_right, all.shown),
        all.saved as f64 / records.len().max(1) as f64,
        ratio(all.saved, all.shown_chars),
        start.shown,
        ratio(start.word_right, start.shown),
        middle.shown,
        ratio(middle.word_right, middle.shown),
    );
}

const CONTEXT_FLOORS: [usize; 4] = [4, 8, 12, 16];
const WORD_END_THRESHOLDS: [f32; 8] = [f32::NEG_INFINITY, -3.0, -2.0, -1.5, -1.0, -0.6, -0.3, -0.1];
const GRID_FIRST: [f32; 5] = [-1.0, -0.8, -0.6, -0.4, -0.2];
const GRID_WORD_END: [f32; 6] = [f32::NEG_INFINITY, -1.5, -1.0, -0.8, -0.6, -0.4];
const GRID_WORDS: [usize; 3] = [2, 3, 6];

fn grid_row(records: &[Record], config: &Config) {
    let mut tally = Tally::default();
    for record in records {
        if let Some(shown) = show(record, config) {
            tally.add(&shown, &record.rest);
        }
    }
    println!(
        "grid first {:>5} word_end {:>5} words {:>2}: shown {:>4} wrong% {:>5.1} word-wrong% {:>5.1} stray% {:>5.1} saved/req {:>5.2}",
        config.min_first_word_logprob,
        config.min_word_end_logprob,
        config.max_words,
        tally.shown,
        ratio(tally.wrong, tally.shown),
        ratio(tally.shown - tally.word_right, tally.shown),
        ratio(tally.stray, tally.shown),
        tally.saved as f64 / records.len().max(1) as f64,
    );
}
const GROUPS: [(&str, &[&str]); 4] = [
    ("de/es", &["german", "spanish"]),
    ("hindi", &["hindi"]),
    ("cjk", &["japanese", "chinese"]),
    ("english", &[]),
];

fn group_of(sample: &str) -> &'static str {
    GROUPS
        .iter()
        .find(|(_, names)| names.contains(&sample))
        .map_or("english", |(group, _)| group)
}

fn group_row(label: String, records: &[Record], config: &Config) {
    let mut line = format!("{label:<20}");
    for (group, _) in GROUPS {
        let mut tally = Tally::default();
        for record in records
            .iter()
            .filter(|record| group_of(&record.sample) == group)
        {
            if let Some(shown) = show(record, config) {
                tally.add(&shown, &record.rest);
            }
        }
        line += &format!(
            " | {group} shown {:>4} wrong% {:>5.1} word-wrong% {:>5.1} stray% {:>5.1} saved/shown {:>5.1}%",
            tally.shown,
            ratio(tally.wrong, tally.shown),
            ratio(tally.shown - tally.word_right, tally.shown),
            ratio(tally.stray, tally.shown),
            ratio(tally.saved, tally.shown_chars)
        );
    }
    println!("{line}");
}

const START_THRESHOLDS: [f32; 7] = [-1.0, -0.8, -0.6, -0.5, -0.4, -0.3, -0.2];

fn start_row(records: &[Record], config: &Config) {
    let mut by_position = [(); POSITIONS.len()].map(|_| Tally::default());
    for record in records {
        if let Some(shown) = show(record, config) {
            let position = position_of(&record.before, &record.completion.text);
            by_position[position as usize].add(&shown, &record.rest);
        }
    }
    let saved: usize = by_position.iter().map(|tally| tally.saved).sum();
    let mut line = format!(
        "min_first {:>5}: saved/req {:>5.2}",
        config.min_first_word_logprob,
        saved as f64 / records.len().max(1) as f64
    );
    for ((_, label), tally) in POSITIONS.iter().zip(&by_position) {
        line += &format!(
            " | {label} shown {:>4} right {:>5.1}%",
            tally.shown,
            ratio(tally.word_right, tally.shown)
        );
    }
    println!("{line}");
}

fn print_start_sweep(records: &[Record], config: &Config) {
    println!("word-start gate (min_first_word_logprob), same completions:");
    for min_first_word_logprob in START_THRESHOLDS {
        let tuned = Config {
            min_first_word_logprob,
            ..config.clone()
        };
        start_row(records, &tuned);
    }
}

pub fn print_sweep(records: &[Record], config: &Config) {
    println!(
        "
sweep over {} requests at fixed positions (post hoc, same completions)",
        records.len()
    );
    print_start_sweep(records, config);
    for threshold in FIRST_THRESHOLDS {
        let tuned = Config {
            min_first_word_logprob: threshold,
            ..config.clone()
        };
        sweep_row(format!("min_first {threshold}"), records, &tuned);
    }
    for threshold in WORD_END_THRESHOLDS {
        let tuned = Config {
            min_word_end_logprob: threshold,
            ..config.clone()
        };
        group_row(format!("word_end {threshold}"), records, &tuned);
    }
    for floor in CONTEXT_FLOORS {
        let early: Vec<&Record> = records
            .iter()
            .filter(|record| record.before.trim().chars().count() < floor)
            .collect();
        let mut tally = Tally::default();
        for record in &early {
            if let Some(shown) = show(record, config) {
                tally.add(&shown, &record.rest);
            }
        }
        println!(
            "context under {floor:>2}: requests {:>4} shown {:>4} wrong% {:>5.1} saved/shown {:>5.1}%",
            early.len(),
            tally.shown,
            ratio(tally.wrong, tally.shown),
            ratio(tally.saved, tally.shown_chars)
        );
    }
    for words in WORD_LIMITS {
        let tuned = Config {
            max_words: words,
            ..config.clone()
        };
        sweep_row(format!("max_words {words}"), records, &tuned);
    }
    for min_first_word_logprob in GRID_FIRST {
        for min_word_end_logprob in GRID_WORD_END {
            for max_words in GRID_WORDS {
                let tuned = Config {
                    min_first_word_logprob,
                    min_word_end_logprob,
                    max_words,
                    ..config.clone()
                };
                grid_row(records, &tuned);
            }
        }
    }
}

pub fn dump(records: &[Record], config: &Config, path: &str) {
    let mut out = String::from(
        "sample,kind,partial,context,last,first,mean,tokens,stop,word_right,stray,accepted,chars\n",
    );
    for record in records {
        let Some(shown) = show(record, config) else {
            continue;
        };
        let partial = split_partial(&record.before).1.trim();
        let kind = if partial.is_empty() {
            "start"
        } else if record.completion.text.starts_with(char::is_whitespace) {
            "next"
        } else {
            "mid"
        };
        let last = match record.before.trim_end().chars().last() {
            Some(c) if c.is_alphanumeric() => "word",
            Some('.' | '!' | '?') => "sentence",
            Some(',' | ';' | ':') => "clause",
            Some(_) => "symbol",
            None => "empty",
        };
        let word = next_word(&shown.text);
        out += &format!(
            "{},{kind},{},{},{last},{},{},{},{:?},{},{},{},{}\n",
            record.sample,
            partial.chars().count(),
            record.before.trim().chars().count(),
            record.completion.first_word_logprob.unwrap_or(f32::NAN),
            record.completion.mean_logprob.unwrap_or(f32::NAN),
            record.completion.tokens,
            record.completion.stop,
            u8::from(!word.trim().is_empty() && record.rest.starts_with(word)),
            u8::from(shown.accepted < shown.text.chars().count()),
            shown.accepted,
            shown.text.chars().count(),
        );
    }
    std::fs::write(path, out).expect("write dump");
}

pub fn trace(records: &[Record], path: &str) {
    let mut out = String::new();
    for record in records {
        let completion = &record.completion;
        out += &format!(
            "{}\t{}\t{:?}\t{}\t{:?}\t{}\t{}\t{}\n",
            record.sample,
            record.position,
            completion.text,
            completion.tokens,
            completion.stop,
            completion.first_word_logprob.unwrap_or(f32::NAN),
            completion.mean_logprob.unwrap_or(f32::NAN),
            record.evaluated,
        );
    }
    std::fs::write(path, out).expect("write trace");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, rest: &str) -> Shown {
        Shown::new(text.to_string(), rest, TabAccepts::Phrase)
    }

    #[test]
    fn after_the_right_words_the_replay_resumes_where_the_engine_asks_again() {
        for (text, rest, accepted, resume) in [
            ("next word", "next word and more", 9, 9),
            ("next wrong", "next right thing", 4, 6),
            ("next worm", "next word", 4, 9),
            ("next wo", "next word", 7, 7),
            ("größe wrong", "größe right", 5, 7),
            ("a b c", "a b d", 3, 5),
        ] {
            let found = shown(text, rest);
            assert_eq!(found.accepted, accepted, "{text:?} {rest:?}");
            assert_eq!(found.resume_after(), resume, "{text:?} {rest:?}");
        }
    }
}
