const MAGNITUDES: &[(&str, i128)] = &[
    ("k", 1_000),
    ("thousand", 1_000),
    ("m", 1_000_000),
    ("mn", 1_000_000),
    ("million", 1_000_000),
    ("bn", 1_000_000_000),
    ("billion", 1_000_000_000),
    ("lakh", 100_000),
    ("lakhs", 100_000),
    ("lac", 100_000),
    ("lacs", 100_000),
    ("crore", 10_000_000),
    ("crores", 10_000_000),
    ("cr", 10_000_000),
];
const CODES: &[&str] = &[
    "usd", "eur", "gbp", "inr", "jpy", "cad", "aud", "chf", "cny", "sgd", "aed", "nzd", "brl",
    "mxn", "krw", "sek", "nok", "dkk", "zar", "pln", "thb", "hkd", "sar", "rub",
];
const SYMBOLS: &[(char, &str)] = &[
    ('$', "$"),
    ('\u{20AC}', "eur"),
    ('\u{A3}', "gbp"),
    ('\u{20B9}', "inr"),
    ('\u{A5}', "jpy"),
    ('\u{20A9}', "krw"),
    ('\u{20BD}', "rub"),
    ('\u{E3F}', "thb"),
    ('\u{20BA}', "try"),
    ('\u{20B1}', "php"),
];
const UNITS: &[&str] = &[
    "day",
    "week",
    "month",
    "year",
    "hour",
    "minute",
    "second",
    "person",
    "people",
    "seat",
    "guest",
    "attendee",
    "member",
    "user",
    "participant",
    "item",
    "unit",
    "page",
    "ticket",
    "room",
];
const WEEKDAYS: &[(&str, &str)] = &[
    ("monday", "1"),
    ("tuesday", "2"),
    ("wednesday", "3"),
    ("thursday", "4"),
    ("friday", "5"),
    ("saturday", "6"),
    ("sunday", "7"),
];
const WEEKDAY_SHORT: &[(&str, &str)] = &[
    ("mon", "1"),
    ("tue", "2"),
    ("tues", "2"),
    ("wed", "3"),
    ("thu", "4"),
    ("thur", "4"),
    ("thurs", "4"),
    ("fri", "5"),
];
const MONTHS: &[(&str, u32)] = &[
    ("january", 1),
    ("jan", 1),
    ("february", 2),
    ("feb", 2),
    ("march", 3),
    ("mar", 3),
    ("april", 4),
    ("apr", 4),
    ("may", 5),
    ("june", 6),
    ("jun", 6),
    ("july", 7),
    ("jul", 7),
    ("august", 8),
    ("aug", 8),
    ("september", 9),
    ("sept", 9),
    ("sep", 9),
    ("october", 10),
    ("oct", 10),
    ("november", 11),
    ("nov", 11),
    ("december", 12),
    ("dec", 12),
];
const ORDINALS: &[&str] = &["st", "nd", "rd", "th"];
const SHARED_MERIDIEMS: &[&str] = &["am"];
const SCALE: i128 = 1_000_000;
const MAX_FRACTION_DIGITS: usize = 6;
const FIRST_YEAR: u32 = 1900;
const LAST_YEAR: u32 = 2100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Word,
    Number,
    Symbol,
    Opaque,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) text: String,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) shape: Shape,
    pub(super) gap_before: bool,
}

impl Token {
    pub(super) fn is_word(&self) -> bool {
        self.shape == Shape::Word
    }

    pub(super) fn lower(&self) -> String {
        self.text.to_lowercase()
    }

    fn is_symbol(&self, symbol: char) -> bool {
        self.shape == Shape::Symbol && self.text.chars().eq([symbol])
    }

    fn is_dash(&self) -> bool {
        self.shape == Shape::Symbol && matches!(self.text.as_str(), "-" | "\u{2013}" | "\u{2014}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Weekday,
    Date,
    Time,
    Amount,
    Percent,
    Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Slot {
    pub(super) kind: Kind,
    pub(super) key: String,
    pub(super) group: String,
    pub(super) year: Option<u32>,
    pub(super) text: String,
    pub(super) start: usize,
    pub(super) end: usize,
    first: usize,
}

impl Slot {
    pub(super) fn comparable(&self, other: &Self) -> bool {
        self.kind == other.kind && self.group == other.group && self.year == other.year
    }

    pub(super) fn agrees(&self, other: &Self) -> bool {
        self.key == other.key
    }

    pub(super) fn extends(&self, typed: &Self, boundary: &str) -> bool {
        let reached = format!("{}{boundary}", typed.text).to_lowercase();
        self.text.to_lowercase().starts_with(&reached)
    }

    pub(super) fn opens_a_range(&self, tokens: &[Token]) -> bool {
        let Some(joiner) = self.first.checked_sub(1).map(|at| &tokens[at]) else {
            return false;
        };
        let word = joiner.is_word().then(|| joiner.lower());
        if word.as_deref() == Some("between") {
            return true;
        }
        let joins =
            joiner.is_dash() || matches!(word.as_deref(), Some("to" | "and" | "through" | "thru"));
        joins
            && self
                .first
                .checked_sub(2)
                .is_some_and(|at| matches!(tokens[at].shape, Shape::Number | Shape::Opaque))
    }
}

fn is_connector(c: char) -> bool {
    matches!(c, '-' | '/' | '_' | '@' | '#' | '\\')
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}')
}

pub(super) fn tokenize(text: &str) -> Vec<Token> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |index: usize| chars.get(index).map(|(_, c)| *c);
    let byte = |index: usize| chars.get(index).map_or(text.len(), |(offset, _)| *offset);
    let mut tokens: Vec<Token> = Vec::new();
    let mut gap = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].1;
        if c.is_whitespace() {
            gap = true;
            i += 1;
            continue;
        }
        let start = i;
        let mut push = |from: usize, to: usize, shape: Shape, gap_before: bool| {
            tokens.push(Token {
                text: text[byte(from)..byte(to)].to_string(),
                start: byte(from),
                end: byte(to),
                shape,
                gap_before,
            });
        };
        if c.is_ascii_digit() {
            let mut j = i;
            while let Some(d) = at(j) {
                let joined =
                    matches!(d, ',' | '.' | ':') && at(j + 1).is_some_and(|n| n.is_ascii_digit());
                if d.is_ascii_digit() || joined {
                    j += 1;
                } else {
                    break;
                }
            }
            let mut end = j;
            while at(end).is_some_and(char::is_alphabetic) {
                end += 1;
            }
            let mixed = end > j && at(end).is_some_and(|n| n.is_ascii_digit());
            let before_connector = start > 0 && at(start - 1).is_some_and(is_connector);
            let after_connector =
                at(j).is_some_and(is_connector) && at(j + 1).is_some_and(char::is_alphanumeric);
            if mixed {
                let mut stop = end;
                while at(stop).is_some_and(char::is_alphanumeric) {
                    stop += 1;
                }
                push(start, stop, Shape::Opaque, gap);
                i = stop;
            } else if before_connector || after_connector {
                push(start, j, Shape::Opaque, gap);
                i = j;
                if end > j {
                    push(j, end, Shape::Word, false);
                    i = end;
                }
            } else {
                push(start, j, Shape::Number, gap);
                i = j;
                if end > j {
                    push(j, end, Shape::Word, false);
                    i = end;
                }
            }
        } else if c.is_alphabetic() {
            let mut j = i;
            while let Some(d) = at(j) {
                let inner = is_apostrophe(d) && j > i && at(j + 1).is_some_and(char::is_alphabetic);
                if d.is_alphanumeric() || inner {
                    j += 1;
                } else {
                    break;
                }
            }
            let opaque = (i..j).any(|k| at(k).is_some_and(|d| d.is_ascii_digit()));
            push(i, j, if opaque { Shape::Opaque } else { Shape::Word }, gap);
            i = j;
        } else {
            push(i, i + 1, Shape::Symbol, gap);
            i += 1;
        }
        gap = false;
    }
    tokens
}

fn grouped(digits: &str) -> Option<String> {
    if !digits.contains(',') {
        return Some(digits.to_string());
    }
    let groups: Vec<&str> = digits.split(',').collect();
    let (first, rest) = groups.split_first()?;
    let (last, middle) = rest.split_last()?;
    let sound = (1..=3).contains(&first.len())
        && last.len() == 3
        && middle
            .iter()
            .all(|group| group.len() == 3 || group.len() == 2)
        && (middle.iter().all(|group| group.len() == 3)
            || middle.iter().all(|group| group.len() == 2));
    sound.then(|| groups.concat())
}

fn decimal(text: &str) -> Option<i128> {
    if text.contains(':') {
        return None;
    }
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if fraction.len() > MAX_FRACTION_DIGITS || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let whole: i128 = grouped(whole)?.parse().ok()?;
    let padded = format!("{fraction:0<width$}", width = MAX_FRACTION_DIGITS);
    let fraction: i128 = padded.parse().ok()?;
    whole.checked_mul(SCALE)?.checked_add(fraction)
}

fn integer(token: &Token) -> Option<u32> {
    if token.shape != Shape::Number || token.text.contains([',', '.', ':']) {
        return None;
    }
    token.text.parse().ok()
}

fn day_of(token: &Token) -> Option<u32> {
    integer(token).filter(|day| (1..=31).contains(day))
}

fn year_of(token: &Token) -> Option<u32> {
    integer(token).filter(|year| token.text.len() == 4 && (FIRST_YEAR..=LAST_YEAR).contains(year))
}

fn month_of(token: &Token) -> Option<u32> {
    if !token.is_word() {
        return None;
    }
    let lower = token.lower();
    let capitalised = token.text.chars().next().is_some_and(char::is_uppercase);
    MONTHS
        .iter()
        .find(|(name, _)| *name == lower)
        .filter(|(name, _)| *name != "may" || capitalised)
        .map(|(_, number)| *number)
}

fn weekday_of(token: &Token) -> Option<&'static str> {
    if !token.is_word() {
        return None;
    }
    let lower = token.lower();
    let capitalised = token.text.chars().next().is_some_and(char::is_uppercase);
    WEEKDAYS
        .iter()
        .chain(WEEKDAY_SHORT.iter().filter(|_| capitalised))
        .find(|(name, _)| *name == lower)
        .map(|(_, number)| *number)
}

fn word_is(token: Option<&Token>, wanted: &[&str]) -> bool {
    token.is_some_and(|token| token.is_word() && wanted.contains(&token.lower().as_str()))
}

struct Scan<'a> {
    text: &'a str,
    tokens: &'a [Token],
}

impl Scan<'_> {
    fn slot(&self, kind: Kind, parts: (String, String, Option<u32>), span: (usize, usize)) -> Slot {
        let (first, last) = span;
        let (start, end) = (self.tokens[first].start, self.tokens[last].end);
        Slot {
            kind,
            key: parts.0,
            group: parts.1,
            year: parts.2,
            text: self.text[start..end].to_string(),
            start,
            end,
            first,
        }
    }

    fn at(&self, index: usize) -> Option<&Token> {
        self.tokens.get(index)
    }

    fn year_after(&self, from: usize) -> Option<(u32, usize)> {
        let comma = usize::from(self.at(from).is_some_and(|t| t.is_symbol(',')));
        let year = self.at(from + comma).and_then(year_of)?;
        Some((year, from + comma))
    }

    fn date_from_month(&self, at: usize) -> Option<(Slot, usize)> {
        let month = month_of(&self.tokens[at])?;
        let day = self.at(at + 1).and_then(day_of)?;
        let mut last = at + 1;
        if word_is(self.at(last + 1), ORDINALS) && !self.tokens[last + 1].gap_before {
            last += 1;
        }
        let mut year = None;
        if let Some((found, index)) = self.year_after(last + 1) {
            year = Some(found);
            last = index;
        }
        let key = format!("{month:02}-{day:02}");
        Some((
            self.slot(Kind::Date, (key, String::new(), year), (at, last)),
            last + 1,
        ))
    }

    fn date_from_day(&self, at: usize) -> Option<(Slot, usize)> {
        let day = day_of(&self.tokens[at])?;
        let mut next = at + 1;
        if word_is(self.at(next), ORDINALS) && !self.tokens[next].gap_before {
            next += 1;
        }
        if word_is(self.at(next), &["of"]) {
            next += 1;
        }
        let month = self.at(next).and_then(month_of)?;
        let mut last = next;
        let mut year = None;
        if let Some((found, index)) = self.year_after(last + 1) {
            year = Some(found);
            last = index;
        }
        let key = format!("{month:02}-{day:02}");
        Some((
            self.slot(Kind::Date, (key, String::new(), year), (at, last)),
            last + 1,
        ))
    }

    fn time(&self, at: usize) -> Option<(Slot, usize)> {
        let token = &self.tokens[at];
        if token.shape != Shape::Number {
            return None;
        }
        let meridiem = self
            .at(at + 1)
            .filter(|next| next.is_word() && matches!(next.lower().as_str(), "am" | "pm"))
            .filter(|next| !next.gap_before || self.tokens[at + 1].start - token.end == 1);
        let dotted = !token.text.contains(':') && token.text.contains('.');
        if dotted && (meridiem.is_none() || self.is_shared_meridiem(at + 1)) {
            return None;
        }
        let (hour, minute) = match token.text.split_once([':', '.']) {
            Some((hour, minute)) if minute.len() == 2 && !minute.contains([':', '.', ',']) => {
                (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?)
            }
            Some(_) => return None,
            None => (integer(token)?, 0),
        };
        if minute > 59 {
            return None;
        }
        let minutes = match meridiem {
            Some(suffix) => {
                if !(1..=12).contains(&hour) {
                    return None;
                }
                let afternoon = suffix.lower() == "pm";
                (hour % 12 + if afternoon { 12 } else { 0 }) * 60 + minute
            }
            None => {
                let sure = token.text.contains(':') && (hour >= 13 || token.text.starts_with('0'));
                if !sure || hour > 23 {
                    return None;
                }
                hour * 60 + minute
            }
        };
        let last = at + usize::from(meridiem.is_some());
        let slot = self.slot(
            Kind::Time,
            (minutes.to_string(), String::new(), None),
            (at, last),
        );
        Some((slot, last + 1))
    }

    fn is_shared_meridiem(&self, suffix: usize) -> bool {
        let spaced = self.tokens[suffix].gap_before;
        let capitalised = self.at(suffix + 1).is_some_and(|next| {
            next.is_word()
                && next.text.starts_with(char::is_uppercase)
                && weekday_of(next).is_none()
                && month_of(next).is_none()
        });
        SHARED_MERIDIEMS.contains(&self.tokens[suffix].lower().as_str()) && spaced && capitalised
    }

    fn magnitude(&self, index: usize) -> Option<i128> {
        let next = self.at(index).filter(|next| next.is_word())?;
        let lower = next.lower();
        MAGNITUDES
            .iter()
            .find(|(name, _)| *name == lower)
            .map(|(_, scale)| *scale)
    }

    fn amount(&self, at: usize) -> Option<(Slot, usize)> {
        let token = &self.tokens[at];
        let (group, number_at) = if token.shape == Shape::Symbol {
            let symbol = token.text.chars().next()?;
            let (_, group) = SYMBOLS.iter().find(|(known, _)| *known == symbol)?;
            ((*group).to_string(), at + 1)
        } else if token.is_word() {
            let lower = token.lower();
            let dotted = usize::from(self.at(at + 1).is_some_and(|t| t.is_symbol('.')));
            let group = if lower == "rs" {
                "inr".to_string()
            } else if CODES.contains(&lower.as_str()) && token.text.chars().all(char::is_uppercase)
            {
                lower
            } else {
                return None;
            };
            (group, at + 1 + dotted)
        } else {
            return None;
        };
        let number = self.at(number_at).filter(|n| n.shape == Shape::Number)?;
        if token.shape == Shape::Symbol && number.gap_before {
            return None;
        }
        let value = decimal(&number.text)?;
        let mut last = number_at;
        let mut scaled = value;
        if let Some(scale) = self.magnitude(last + 1) {
            scaled = value.checked_mul(scale)?;
            last += 1;
        }
        let slot = self.slot(Kind::Amount, (scaled.to_string(), group, None), (at, last));
        Some((slot, last + 1))
    }

    fn amount_after_number(&self, at: usize) -> Option<(Slot, usize)> {
        let number = &self.tokens[at];
        let value = decimal(&number.text)?;
        let mut last = at;
        let mut scaled = value;
        if let Some(scale) = self.magnitude(last + 1) {
            scaled = value.checked_mul(scale)?;
            last += 1;
        }
        let code = self.at(last + 1).filter(|t| t.is_word())?;
        let lower = code.lower();
        if !CODES.contains(&lower.as_str()) || !code.text.chars().all(char::is_uppercase) {
            return None;
        }
        let slot = self.slot(
            Kind::Amount,
            (scaled.to_string(), lower, None),
            (at, last + 1),
        );
        Some((slot, last + 2))
    }

    fn percent(&self, at: usize) -> Option<(Slot, usize)> {
        let value = decimal(&self.tokens[at].text)?;
        let sign = self.at(at + 1)?;
        let spelled = sign.is_word() && sign.lower() == "percent";
        let symbol = sign.is_symbol('%') && !sign.gap_before;
        if !(spelled || symbol) {
            return None;
        }
        let slot = self.slot(
            Kind::Percent,
            (value.to_string(), "%".into(), None),
            (at, at + 1),
        );
        Some((slot, at + 2))
    }

    fn quantity(&self, at: usize) -> Option<(Slot, usize)> {
        let value = decimal(&self.tokens[at].text)?;
        let unit = self.at(at + 1).filter(|t| t.is_word())?;
        let lower = unit.lower();
        let singular = lower.strip_suffix('s').unwrap_or(&lower);
        let singular = if lower == "people" {
            "person"
        } else {
            singular
        };
        if !UNITS.contains(&singular) {
            return None;
        }
        let slot = self.slot(
            Kind::Quantity,
            (value.to_string(), singular.to_string(), None),
            (at, at + 1),
        );
        Some((slot, at + 2))
    }

    fn weekday(&self, at: usize) -> Option<(Slot, usize)> {
        let key = weekday_of(&self.tokens[at])?;
        let slot = self.slot(
            Kind::Weekday,
            (key.to_string(), String::new(), None),
            (at, at),
        );
        Some((slot, at + 1))
    }

    fn slot_at(&self, at: usize) -> Option<(Slot, usize)> {
        let token = &self.tokens[at];
        match token.shape {
            Shape::Word => self
                .date_from_month(at)
                .or_else(|| self.weekday(at))
                .or_else(|| self.amount(at)),
            Shape::Number => self
                .date_from_day(at)
                .or_else(|| self.time(at))
                .or_else(|| self.amount_after_number(at))
                .or_else(|| self.percent(at))
                .or_else(|| self.quantity(at)),
            Shape::Symbol => self.amount(at),
            Shape::Opaque => None,
        }
    }
}

pub(super) fn scan(text: &str, tokens: &[Token]) -> Vec<Slot> {
    let scan = Scan { text, tokens };
    let mut slots = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        match scan.slot_at(at) {
            Some((slot, next)) => {
                slots.push(slot);
                at = next;
            }
            None => at += 1,
        }
    }
    slots
}
