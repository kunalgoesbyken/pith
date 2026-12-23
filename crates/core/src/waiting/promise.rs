use unicode_segmentation::UnicodeSegmentation;

use crate::civil::{civil_from_days, days_from_civil};
use crate::facts::{Moment, moments};
use crate::sources::weekday;
use crate::style::is_latin;

const DAY: i64 = 24 * 60 * 60;
const MAX_CHARS: usize = 300;
const MAX_AHEAD_DAYS: i64 = 90;
const FRIDAY: i64 = 5;
const MIN_PER_HOUR: i64 = 60;
const MIN_PER_DAY: i64 = 24 * MIN_PER_HOUR;

const FIRST_PERSON: &[&[&str]] = &[
    &["i'll"],
    &["we'll"],
    &["i", "will"],
    &["we", "will"],
    &["i", "shall"],
    &["we", "shall"],
    &["i'm", "going", "to"],
    &["im", "going", "to"],
    &["i", "am", "going", "to"],
    &["i'm", "gonna"],
    &["im", "gonna"],
    &["i", "promise", "to"],
    &["i", "promise", "i'll"],
    &["i", "promise", "ill"],
];
const BARE: &[&[&str]] = &[
    &["well"],
    &["will"],
    &["going", "to"],
    &["gonna"],
    &["promise", "to"],
    &["happy", "to"],
];
const ILL: &str = "ill";
const ILL_LEAD: usize = 5;
const NOT_SICK: &[&str] = &[
    "am", "is", "are", "was", "were", "be", "been", "feel", "feels", "feeling", "felt", "im",
    "i'm", "so", "very", "too", "got", "get", "gets", "really", "quite", "a",
];
const FILLERS: &[&str] = &[
    "ok", "okay", "sure", "yes", "yeah", "yep", "alright", "hi", "hey", "thanks", "so", "also",
    "cool", "cheers", "sorry", "and", "then", "heads", "up",
];
const ADVERBS: &[&str] = &[
    "definitely",
    "also",
    "just",
    "really",
    "totally",
    "personally",
    "gladly",
    "certainly",
    "happily",
    "absolutely",
];
const NOT_COMMITMENTS: &[&str] = &[
    "see", "miss", "need", "want", "know", "like", "love", "hate", "think", "feel", "wait", "stay",
    "go", "turn", "become", "sleep", "bed", "rest", "relax", "nap", "done", "worth", "known",
    "aware", "fine", "good",
];
const NOT_COMMITMENT_PHRASES: &[&[&str]] = &[&["have", "to"], &["take", "time"]];
const COMMITMENT_PHRASES: &[&[&str]] = &[&["take", "a", "look"]];
const SELF_VERBS: &[&str] = &["have", "get", "take", "grab", "catch", "do"];
const SELF_REACH: usize = 3;
const SELF_WORDS: &[&str] = &[
    "off",
    "holiday",
    "vacation",
    "break",
    "lunch",
    "dinner",
    "breakfast",
    "coffee",
    "tea",
    "nap",
    "lie",
    "shower",
    "haircut",
    "bath",
    "walk",
    "swim",
    "think",
    "rest",
    "sleep",
    "drink",
    "beer",
    "gym",
];
const BE_PLACES: &[&str] = &["there", "here", "home"];
const FUNCTION_WORDS: &[&str] = &[
    "the", "a", "an", "to", "for", "in", "on", "at", "with", "of", "by", "from", "as", "and",
    "again", "now", "you", "he", "she", "they", "it", "we", "i", "this", "that", "everyone",
];
const VETOES: &[&str] = &[
    "not",
    "never",
    "no",
    "nobody",
    "none",
    "nothing",
    "cannot",
    "dont",
    "wont",
    "cant",
    "didnt",
    "isnt",
    "wasnt",
    "couldnt",
    "wouldnt",
    "shouldnt",
    "havent",
    "if",
    "unless",
    "whenever",
    "when",
    "once",
    "until",
    "till",
    "whether",
    "assuming",
    "depends",
    "provided",
    "subject",
    "or",
    "either",
    "but",
    "however",
    "though",
    "although",
    "every",
    "each",
    "daily",
    "weekly",
    "monthly",
    "always",
    "usually",
    "lol",
    "lmao",
    "haha",
    "jk",
    "kidding",
    "joking",
    "pigs",
    "hell",
    "mean",
    "said",
    "says",
    "told",
    "promised",
    "know",
    "knows",
    "bet",
    "believe",
    "reckon",
    "doubt",
    "suppose",
    "wonder",
    "asked",
    "ask",
    "imagine",
    "maybe",
    "perhaps",
    "probably",
    "possibly",
    "hopefully",
    "might",
    "may",
    "could",
    "would",
    "should",
    "can",
    "try",
    "trying",
    "attempt",
    "aim",
    "hope",
    "hoping",
    "wish",
    "think",
    "guess",
    "planning",
    "want",
];
const REASSURANCES: &[&[&str]] = &[
    &["dont", "worry"],
    &["don't", "worry"],
    &["no", "worries"],
    &["no", "problem"],
];
const SHORT_DAYS: &[(&str, &str)] = &[
    ("mon", "monday"),
    ("tue", "tuesday"),
    ("tues", "tuesday"),
    ("wed", "wednesday"),
    ("thu", "thursday"),
    ("thur", "thursday"),
    ("thurs", "thursday"),
    ("fri", "friday"),
    ("sat", "saturday"),
    ("sun", "sunday"),
];
const DAY_PREPOSITIONS: &[&str] = &["by", "on", "this", "next", "before"];
const FOLLOWING_JOINS: &[&str] = &["and", "then"];
const PAST: &[&str] = &["was", "were", "been", "had", "did", "ever"];
const TAGS: &[&str] = &["ok", "okay", "right", "alright", "yeah", "deal"];
const QUOTES: [char; 4] = ['"', '\u{201C}', '\u{201D}', '`'];
const FACES: [std::ops::RangeInclusive<char>; 2] =
    ['\u{1F600}'..='\u{1F64E}', '\u{1F910}'..='\u{1F92F}'];
const CLAUSE_ENDS: [char; 9] = [',', ';', ':', '.', '!', '?', '(', ')', '\u{2014}'];
const CLAUSE_JOINS: &[&str] = &["and", "so", "then"];
const TONIGHT: &[&str] = &["tonight", "tonite", "eod", "cob"];
const SPELLINGS: &[(&str, &str)] = &[
    ("tmrw", "tomorrow"),
    ("tmr", "tomorrow"),
    ("tmw", "tomorrow"),
    ("2moro", "tomorrow"),
    ("2morrow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("tonite", "tonight"),
];
const NAMED_DAYS: &[(&[&str], (i64, i64))] = &[
    (&["christmas", "eve"], (12, 24)),
    (&["christmas", "day"], (12, 25)),
    (&["boxing", "day"], (12, 26)),
    (&["new", "year", "eve"], (12, 31)),
    (&["new", "years", "eve"], (12, 31)),
    (&["new", "year", "day"], (1, 1)),
    (&["new", "years", "day"], (1, 1)),
    (&["end", "of", "the", "year"], (12, 31)),
    (&["end", "of", "year"], (12, 31)),
    (&["year", "is", "out"], (12, 31)),
];
const NUMBER_WORDS: &[(&str, i64)] = &[
    ("a", 1),
    ("an", 1),
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
];

enum When {
    Day(i64),
    Soft(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promise {
    pub day: i64,
    pub what: String,
}

fn raw_words(text: &str) -> Vec<String> {
    text.replace('\u{2019}', "'")
        .unicode_words()
        .map(|word| word.strip_suffix("'s").unwrap_or(word).to_string())
        .collect()
}

fn words_of(text: &str) -> Vec<String> {
    raw_words(text)
        .into_iter()
        .map(|word| word.to_lowercase())
        .collect()
}

fn spelled_out(word: &str, previous: Option<&str>) -> Option<&'static str> {
    let lower = word.to_lowercase();
    let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
    SPELLINGS
        .iter()
        .find(|(short, _)| *short == bare)
        .or_else(|| {
            let after_preposition =
                previous.is_some_and(|before| DAY_PREPOSITIONS.contains(&before));
            SHORT_DAYS
                .iter()
                .filter(|_| after_preposition)
                .find(|(short, _)| *short == bare)
        })
        .map(|(_, full)| *full)
}

fn normalised(clause: &str) -> String {
    let mut previous: Option<String> = None;
    clause
        .split_whitespace()
        .map(|token| {
            let replaced = spelled_out(token, previous.as_deref()).map_or_else(
                || token.to_string(),
                |full| {
                    let tail: String = token
                        .chars()
                        .rev()
                        .take_while(|c| !c.is_alphanumeric())
                        .collect();
                    format!("{full}{}", tail.chars().rev().collect::<String>())
                },
            );
            previous = Some(token.to_lowercase());
            replaced
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_reassurances(words: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut at = 0;
    while at < words.len() {
        match REASSURANCES
            .iter()
            .find(|phrase_words| phrase(words, at, phrase_words))
        {
            Some(skipped) => at += skipped.len(),
            None => {
                kept.push(words[at].clone());
                at += 1;
            }
        }
    }
    kept
}

fn is_tag_question(text: &str) -> bool {
    text.trim_end()
        .strip_suffix('?')
        .filter(|asked| !asked.contains('?'))
        .and_then(|asked| asked.rsplit_once(','))
        .map(|(_, tail)| words_of(tail))
        .is_some_and(|tail| {
            !tail.is_empty() && tail.iter().all(|word| TAGS.contains(&word.as_str()))
        })
}

fn is_vetoed(text: &str, words: &[String]) -> bool {
    (text.contains('?') && !is_tag_question(text))
        || text.contains(QUOTES)
        || text
            .chars()
            .any(|c| FACES.iter().any(|faces| faces.contains(&c)))
        || without_reassurances(words).iter().any(|word| {
            word.ends_with("n't")
                || word == "i'd"
                || VETOES.contains(&word.as_str())
                || PAST.contains(&word.as_str())
        })
}

fn phrase(words: &[String], at: usize, wanted: &[&str]) -> bool {
    words
        .get(at..at + wanted.len())
        .is_some_and(|found| found.iter().map(String::as_str).eq(wanted.iter().copied()))
}

fn marker_at(words: &[String], table: &[&[&str]], start: usize) -> Option<usize> {
    table
        .iter()
        .find(|marker| phrase(words, start, marker))
        .map(|marker| start + marker.len())
}

fn marker_span(words: &[String]) -> Option<(usize, usize)> {
    let lead = words
        .iter()
        .take_while(|word| FILLERS.contains(&word.as_str()))
        .count();
    let after_well = lead + usize::from(words.get(lead).is_some_and(|word| word == "well"));
    (lead..=after_well)
        .find_map(|start| marker_at(words, FIRST_PERSON, start).map(|end| (start, end)))
        .or_else(|| marker_at(words, BARE, lead).map(|end| (lead, end)))
        .or_else(|| {
            let at = words
                .iter()
                .take(ILL_LEAD + 1)
                .position(|word| word == ILL)?;
            let sick = words[..at]
                .iter()
                .any(|word| NOT_SICK.contains(&word.as_str()));
            (!sick).then_some((at, at + 1))
        })
}

fn names_weekday(word: &str) -> bool {
    moments(word)
        .iter()
        .any(|(_, moment)| matches!(moment, Moment::Weekday(_)))
}

fn is_time_word(word: &str) -> bool {
    word == "tomorrow" || TONIGHT.contains(&word) || word == "today" || names_weekday(word)
}

fn is_commitment(rest: &[String], at: usize) -> bool {
    let action = rest[at].as_str();
    if COMMITMENT_PHRASES
        .iter()
        .any(|wanted| phrase(rest, at, wanted))
    {
        return true;
    }
    if action == "be" {
        return rest
            .get(at + 1)
            .is_some_and(|next| BE_PLACES.contains(&next.as_str()));
    }
    let refused = NOT_COMMITMENTS.contains(&action)
        || FUNCTION_WORDS.contains(&action)
        || is_time_word(action)
        || NOT_COMMITMENT_PHRASES
            .iter()
            .any(|wanted| phrase(rest, at, wanted))
        || (SELF_VERBS.contains(&action)
            && rest[at + 1..]
                .iter()
                .take(SELF_REACH)
                .any(|word| SELF_WORDS.contains(&word.as_str())));
    !refused
}

fn commitment(words: &[String], raw: &[String]) -> Option<String> {
    let (start, end) = marker_span(words)?;
    let rest = &words[end..];
    let at = rest
        .iter()
        .position(|word| !ADVERBS.contains(&word.as_str()))?;
    let planning = words[start..end]
        .iter()
        .any(|word| word == "going" || word == "gonna");
    let named = raw[end + at].starts_with(char::is_uppercase);
    (is_commitment(rest, at) && !(planning && named)).then(|| rest[at].clone())
}

fn days_in_month(year: i64, month: i64) -> i64 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    days_from_civil(next_year, next_month, 1) - days_from_civil(year, month, 1)
}

fn date_on_or_after(today: i64, month: i64, day: i64, year: Option<i64>) -> Option<i64> {
    let (this_year, _, _) = civil_from_days(today);
    let valid =
        |year: i64| (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day);
    let found = |year: i64| valid(year).then(|| days_from_civil(year, month, day));
    match year {
        Some(year) => found(year),
        None => found(this_year)
            .filter(|found| *found >= today)
            .or_else(|| found(this_year + 1)),
    }
}

fn day_of_month_after(today: i64, day: i64) -> Option<i64> {
    (0..=MAX_AHEAD_DAYS)
        .map(|ahead| today + ahead)
        .find(|candidate| civil_from_days(*candidate).2 == day)
}

fn iso_weekday(day: i64) -> i64 {
    match weekday(day) {
        0 => 7,
        other => other as i64,
    }
}

fn weekday_from(today: i64, wanted: i64, before: Option<&str>) -> Option<i64> {
    let now = iso_weekday(today);
    let ahead = (wanted - now).rem_euclid(7);
    match before {
        Some("next") => (wanted <= now).then_some(today + if ahead == 0 { 7 } else { ahead }),
        Some("this") => (wanted >= now).then_some(today + ahead),
        _ => (ahead != 0).then_some(today + ahead),
    }
}

fn number_of(word: &str) -> Option<i64> {
    word.parse().ok().or_else(|| {
        NUMBER_WORDS
            .iter()
            .find(|(name, _)| *name == word)
            .map(|(_, value)| *value)
    })
}

fn ordinal_of(word: &str) -> Option<i64> {
    let digits = word
        .strip_suffix("st")
        .or_else(|| word.strip_suffix("nd"))
        .or_else(|| word.strip_suffix("rd"))
        .or_else(|| word.strip_suffix("th"))?;
    digits.parse().ok().filter(|day| (1..=31).contains(day))
}

fn is_next_week(words: &[String], at: usize) -> bool {
    phrase(words, at, &["next", "week"])
}

fn relative(words: &[String], at: usize, (today, minute): (i64, i64)) -> Option<When> {
    let now = iso_weekday(today);
    let word = words[at].as_str();
    let previous = at.checked_sub(1).map(|before| words[before].as_str());
    if word == "today" {
        return Some(When::Day(today));
    }
    if word == "tomorrow" {
        return Some(When::Day(today + 1));
    }
    if TONIGHT.contains(&word) || phrase(words, at, &["end", "of", "day"]) {
        return Some(When::Soft(today));
    }
    if phrase(words, at, &["end", "of", "the", "day"]) {
        return Some(When::Soft(today));
    }
    if word == "weekend" && matches!(previous, Some("this" | "the")) && now <= FRIDAY {
        return Some(When::Day(today + 6 - now));
    }
    if word == "lunch" && matches!(previous, Some("before" | "after")) {
        return Some(When::Soft(today));
    }
    if matches!(word, "this" | "later")
        && words
            .get(at + 1)
            .is_some_and(|next| ["evening", "afternoon", "morning"].contains(&next.as_str()))
    {
        return Some(When::Soft(today));
    }
    let week_end = phrase(words, at, &["end", "of", "the", "week"])
        || phrase(words, at, &["end", "of", "week"])
        || phrase(words, at, &["this", "week"]);
    if week_end && now <= FRIDAY {
        return Some(When::Day(today + FRIDAY - now));
    }
    if is_next_week(words, at) && !previous.is_some_and(names_weekday) {
        return Some(When::Day(today + FRIDAY + 7 - now));
    }
    if phrase(words, at, &["end", "of", "the", "month"])
        || phrase(words, at, &["end", "of", "month"])
    {
        let (year, month, _) = civil_from_days(today);
        return Some(When::Day(days_from_civil(
            year,
            month,
            days_in_month(year, month),
        )));
    }
    if let Some((_, (month, day))) = NAMED_DAYS
        .iter()
        .find(|(names, _)| phrase(words, at, names))
    {
        return date_on_or_after(today, *month, *day, None).map(When::Day);
    }
    if word == "in" {
        let count = number_of(words.get(at + 1)?)?;
        let unit = words.get(at + 2)?.as_str();
        let minutes = match unit.trim_end_matches('s') {
            "minute" | "min" => count,
            "hour" | "hr" => count * MIN_PER_HOUR,
            "day" => return Some(When::Day(today + count)),
            "week" => return Some(When::Day(today + 7 * count)),
            _ => return None,
        };
        return Some(When::Day(today + (minute + minutes) / MIN_PER_DAY));
    }
    if previous.is_some_and(|before| before == "the" || names_weekday(before)) {
        return ordinal_of(word).and_then(|day| day_of_month_after(today, day).map(When::Day));
    }
    None
}

fn is_dated(tail: &[String], after: &str) -> bool {
    let named = tail.get(1).is_some_and(|word| ordinal_of(word).is_some())
        || (tail.get(1).is_some_and(|word| word == "the")
            && tail.get(2).is_some_and(|word| ordinal_of(word).is_some()));
    named
        || moments(after)
            .first()
            .is_some_and(|(start, moment)| *start == 0 && matches!(moment, Moment::Date { .. }))
}

fn when_in(text: &str, words: &[String], (today, minute): (i64, i64)) -> Option<Option<i64>> {
    let mut days = Vec::new();
    let mut soft = Vec::new();
    let mut clock = Vec::new();
    for at in 0..words.len() {
        match relative(words, at, (today, minute)) {
            Some(When::Day(day)) => days.push(day),
            Some(When::Soft(day)) => soft.push(day),
            None => {}
        }
    }
    for (start, moment) in moments(text) {
        match moment {
            Moment::Weekday(wanted) => {
                let tail = words_of(&text[start..]);
                let after = text[start..]
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, rest)| rest.trim_start());
                if is_dated(&tail, after) {
                    continue;
                }
                if phrase(&tail, 1, &["next", "week"]) {
                    days.push(today + 8 - iso_weekday(today) + i64::from(wanted) - 1);
                    continue;
                }
                let before = words_of(&text[..start]).pop();
                match weekday_from(today, i64::from(wanted), before.as_deref()) {
                    Some(day) => days.push(day),
                    None => return Some(None),
                }
            }
            Moment::Date { month, day, year } => {
                match date_on_or_after(today, i64::from(month), i64::from(day), year.map(i64::from))
                {
                    Some(found) => days.push(found),
                    None => return Some(None),
                }
            }
            Moment::Clock(at) => clock.push(today + i64::from(i64::from(at) <= minute)),
        }
    }
    let chosen = [days, soft, clock]
        .into_iter()
        .find(|found| !found.is_empty())?;
    let first = chosen[0];
    Some(
        chosen
            .iter()
            .all(|day| *day == first)
            .then_some(first)
            .filter(|day| (today..=today + MAX_AHEAD_DAYS).contains(day)),
    )
}

fn clauses(sentence: &str) -> Vec<String> {
    let mut found = Vec::new();
    for part in sentence.split(CLAUSE_ENDS) {
        let mut current: Vec<&str> = Vec::new();
        for token in part.split_whitespace() {
            let lowered = token.to_lowercase();
            if CLAUSE_JOINS.contains(&lowered.as_str()) && !current.is_empty() {
                found.push(current.join(" "));
                current.clear();
            }
            current.push(token);
        }
        if !current.is_empty() {
            found.push(current.join(" "));
        }
    }
    found
}

fn date_for(
    clauses: &[String],
    at: usize,
    when: impl Fn(&str) -> Option<Option<i64>>,
) -> Option<i64> {
    let own = when(&clauses[at]);
    let before = at
        .checked_sub(1)
        .and_then(|previous| when(&clauses[previous]));
    let following = clauses[at + 1..]
        .iter()
        .take_while(|clause| {
            words_of(clause)
                .first()
                .is_some_and(|first| FOLLOWING_JOINS.contains(&first.as_str()))
        })
        .find_map(|clause| when(clause));
    own.or(before).or(following).flatten()
}

fn promises_in(sentence: &str, typed_local: i64) -> Vec<(String, i64)> {
    let today = typed_local.div_euclid(DAY);
    let minute = typed_local.rem_euclid(DAY) / 60;
    if !is_latin(sentence) {
        return Vec::new();
    }
    let clauses: Vec<String> = clauses(sentence)
        .iter()
        .map(|clause| normalised(clause))
        .collect();
    if is_vetoed(sentence, &words_of(sentence)) {
        return Vec::new();
    }
    let when = |clause: &str| when_in(clause, &words_of(clause), (today, minute));
    let mut found = Vec::new();
    for (index, clause) in clauses.iter().enumerate() {
        let Some(action) = commitment(&words_of(clause), &raw_words(clause)) else {
            continue;
        };
        if let Some(day) = date_for(&clauses, index, when) {
            found.push((action, day));
        }
    }
    found
}

fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let ends = matches!(c, '.' | '!' | '?')
            && chars.peek().is_none_or(|(_, next)| next.is_whitespace());
        if ends {
            found.push(&text[start..at + c.len_utf8()]);
            start = at + c.len_utf8();
        }
    }
    found.push(&text[start..]);
    found
        .into_iter()
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .collect()
}

pub fn find_promise(text: &str, typed_local: i64) -> Option<Promise> {
    if text.chars().count() > MAX_CHARS {
        return None;
    }
    let mut found: Vec<(String, Promise)> = Vec::new();
    for sentence in sentences(text) {
        for (action, day) in promises_in(sentence, typed_local) {
            let promise = Promise {
                day,
                what: sentence.to_string(),
            };
            found.push((action, promise));
        }
    }
    let disagree = found.iter().any(|(action, promise)| {
        found
            .iter()
            .any(|(other, later)| other == action && later.day != promise.day)
    });
    if disagree {
        return None;
    }
    found
        .into_iter()
        .map(|(_, promise)| promise)
        .min_by_key(|promise| promise.day)
}
