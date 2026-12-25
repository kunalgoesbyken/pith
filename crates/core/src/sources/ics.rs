mod zones;

use std::collections::HashMap;

use zones::Zones;

use super::calendar::{Appointment, appointment_entry};
use super::clock::Zone;
use super::{CALENDAR_AHEAD_DAYS, CALENDAR_BACK_DAYS, DAY, Entry, Kind, MAX_ENTRIES, weekday};
use crate::civil::{civil_from_days, days_from_civil};
use crate::log::log;

pub const MAX_ICS_BYTES: usize = 16 * 1024 * 1024;
const MAX_LINE: usize = 8 * 1024;
const MAX_STEPS: u64 = 2_000_000;
const MAX_EVENT_STEPS: u64 = 50_000;
const MAX_SERIES: usize = 20_000;
const MAX_PEOPLE: usize = 20;
const MAX_EXDATES: usize = 500;
const WEEK: i64 = 7;
const ZONE_REACH_DAYS: i64 = 3;
const MAX_INTERVAL: i64 = 10_000;
const MAX_SET_POS: u64 = 366;
const MAX_RULE_LIST: usize = 64;
const MAX_LENGTH: i64 = 100 * 366 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clock {
    Floating,
    Utc,
    Zoned(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    secs: i64,
    all_day: bool,
    clock: Clock,
}

impl Stamp {
    fn matches(self, start: i64) -> bool {
        if self.all_day {
            self.secs.div_euclid(DAY) == start.div_euclid(DAY)
        } else {
            self.secs == start
        }
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn number(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn instant(value: &str) -> Option<Stamp> {
    let value = value.trim();
    let (date, time) = match value.split_once(['T', 't']) {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    if date.len() != 8 || !date.is_ascii() {
        return None;
    }
    let (year, month, day) = (
        number(&date[..4])?,
        number(&date[4..6])?,
        number(&date[6..])?,
    );
    if !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    let midnight = days_from_civil(year, month, day) * DAY;
    let Some(time) = time else {
        return Some(Stamp {
            secs: midnight,
            all_day: true,
            clock: Clock::Floating,
        });
    };
    let utc = time.ends_with(['Z', 'z']);
    let clock = time.trim_end_matches(['Z', 'z']);
    if clock.len() != 6 || !clock.is_ascii() {
        return None;
    }
    let (hour, minute, second) = (
        number(&clock[..2])?,
        number(&clock[2..4])?,
        number(&clock[4..])?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(Stamp {
        secs: midnight + hour * 3600 + minute * 60 + second.min(59),
        all_day: false,
        clock: if utc { Clock::Utc } else { Clock::Floating },
    })
}

fn stamp(value: &str, params: &str, zones: &Zones) -> Option<Stamp> {
    let at = instant(value)?;
    if at.all_day || at.clock == Clock::Utc {
        return Some(at);
    }
    match param(params, "TZID") {
        Some(name) => Some(Stamp {
            clock: Clock::Zoned(zones.find(&name)?),
            ..at
        }),
        None => Some(at),
    }
}

fn duration(value: &str) -> Option<i64> {
    let (sign, rest) = match value.trim().strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.trim().trim_start_matches('+')),
    };
    let rest = rest.strip_prefix('P')?;
    let mut total = 0i64;
    let mut digits = String::new();
    let mut in_time = false;
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' => {
                digits.push(c);
                continue;
            }
            'T' => {
                in_time = true;
                continue;
            }
            'W' => WEEK * DAY,
            'D' => DAY,
            'H' if in_time => 3600,
            'M' if in_time => 60,
            'S' if in_time => 1,
            _ => return None,
        };
        total = total.checked_add(number(&digits)?.checked_mul(unit)?)?;
        digits.clear();
    }
    digits.is_empty().then_some(total * sign)
}

fn split_quoted(text: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut quoted, mut start) = (false, 0);
    for (index, c) in text.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == separator && !quoted {
            parts.push(&text[start..index]);
            start = index + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts
}

struct Line<'a> {
    name: String,
    params: &'a str,
    value: &'a str,
}

fn split_line(line: &str) -> Option<Line<'_>> {
    let (mut quoted, mut colon) = (false, None);
    for (index, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == ':' && !quoted {
            colon = Some(index);
            break;
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some(Line {
        name: name.trim().to_ascii_uppercase(),
        params,
        value,
    })
}

fn param(params: &str, wanted: &str) -> Option<String> {
    split_quoted(params, ';').into_iter().find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case(wanted)
            .then(|| value.trim().trim_matches('"').to_string())
    })
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, PartialEq, Eq)]
struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<i64>,
    until: Option<Stamp>,
    by_day: Vec<(Option<i64>, usize)>,
    by_month_day: Vec<i64>,
    by_month: Vec<i64>,
    by_set_pos: Vec<i64>,
}

fn weekday_code(code: &str) -> Option<usize> {
    ["SU", "MO", "TU", "WE", "TH", "FR", "SA"]
        .iter()
        .position(|name| name.eq_ignore_ascii_case(code))
}

fn by_day(value: &str) -> Option<Vec<(Option<i64>, usize)>> {
    value
        .split(',')
        .map(|item| {
            let item = item.trim();
            let split = item.len().checked_sub(2)?;
            if !item.is_char_boundary(split) {
                return None;
            }
            let (ordinal, code) = item.split_at(split);
            let ordinal = match ordinal {
                "" => None,
                text => Some(text.trim_start_matches('+').parse::<i64>().ok()?),
            };
            Some((ordinal, weekday_code(code)?))
        })
        .collect()
}

fn integers(value: &str) -> Option<Vec<i64>> {
    value
        .split(',')
        .map(|item| item.trim().trim_start_matches('+').parse().ok())
        .collect()
}

fn rule(text: &str, zone: bool) -> Option<Rule> {
    let mut rule = Rule {
        freq: Freq::Daily,
        interval: 1,
        count: None,
        until: None,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        by_month: Vec::new(),
        by_set_pos: Vec::new(),
    };
    let mut freq = None;
    for part in text.split(';') {
        let (key, value) = part.split_once('=')?;
        match key.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = Some(match value.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => Freq::Daily,
                    "WEEKLY" => Freq::Weekly,
                    "MONTHLY" => Freq::Monthly,
                    "YEARLY" => Freq::Yearly,
                    _ => return None,
                });
            }
            "INTERVAL" => rule.interval = number(value.trim())?.clamp(1, MAX_INTERVAL),
            "COUNT" => rule.count = Some(number(value.trim())?),
            "UNTIL" => rule.until = Some(instant(value)?),
            "BYDAY" => rule.by_day = by_day(value)?,
            "BYMONTHDAY" => rule.by_month_day = integers(value)?,
            "BYMONTH" => rule.by_month = integers(value)?,
            "BYSETPOS" => rule.by_set_pos = integers(value)?,
            "BYHOUR" | "BYMINUTE" | "BYSECOND" if zone => {}
            "WKST" => {}
            _ => return None,
        }
    }
    rule.freq = freq?;
    let ordinals = rule.by_day.iter().any(|(ordinal, _)| ordinal.is_some());
    let plain_only = matches!(rule.freq, Freq::Daily | Freq::Weekly);
    let loose_year =
        rule.freq == Freq::Yearly && rule.by_month.is_empty() && !rule.by_day.is_empty();
    let positions = rule
        .by_set_pos
        .iter()
        .all(|at| (1..=MAX_SET_POS).contains(&at.unsigned_abs()))
        && matches!(rule.freq, Freq::Monthly | Freq::Yearly)
        && !(rule.by_day.is_empty() && rule.by_month_day.is_empty() && rule.by_month.is_empty());
    let set_ok = rule.by_set_pos.is_empty() || positions;
    let bounded = [
        rule.by_day.len(),
        rule.by_month_day.len(),
        rule.by_month.len(),
        rule.by_set_pos.len(),
    ]
    .iter()
    .all(|size| *size <= MAX_RULE_LIST);
    let usable = (!ordinals || !plain_only) && !loose_year && set_ok && bounded;
    usable.then_some(rule)
}

fn picked(rule: &Rule, days: Vec<i64>) -> Vec<i64> {
    if rule.by_set_pos.is_empty() {
        return days;
    }
    let size = days.len() as i64;
    let mut found: Vec<i64> = rule
        .by_set_pos
        .iter()
        .filter_map(|at| usize::try_from(if *at > 0 { *at - 1 } else { size + *at }).ok())
        .filter_map(|index| days.get(index).copied())
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

struct Work {
    steps: u64,
    own: u64,
}

enum Over {
    Event,
    Budget,
}

impl Work {
    fn tick(&mut self) -> Result<(), Over> {
        self.steps += 1;
        self.own += 1;
        if self.steps > MAX_STEPS {
            return Err(Over::Budget);
        }
        if self.own > MAX_EVENT_STEPS {
            return Err(Over::Event);
        }
        Ok(())
    }
}

fn month_days(rule: &Rule, year: i64, month: i64, fallback: i64) -> Vec<i64> {
    let size = days_in_month(year, month);
    let first = days_from_civil(year, month, 1);
    let mut days: Vec<i64> = if !rule.by_month_day.is_empty() {
        rule.by_month_day
            .iter()
            .map(|day| if *day < 0 { size + day + 1 } else { *day })
            .filter(|day| (1..=size).contains(day))
            .map(|day| first + day - 1)
            .filter(|day| {
                rule.by_day.is_empty() || rule.by_day.iter().any(|(_, wd)| *wd == weekday(*day))
            })
            .collect()
    } else if !rule.by_day.is_empty() {
        let mut found = Vec::new();
        for (ordinal, wd) in &rule.by_day {
            let all: Vec<i64> = (first..first + size)
                .filter(|day| weekday(*day) == *wd)
                .collect();
            match ordinal {
                None => found.extend(all),
                Some(n) if *n > 0 => found.extend(all.get((*n - 1) as usize).copied()),
                Some(n) if *n < 0 => {
                    let from_end = n.unsigned_abs() as usize;
                    found.extend(
                        all.len()
                            .checked_sub(from_end)
                            .and_then(|at| all.get(at))
                            .copied(),
                    );
                }
                Some(_) => {}
            }
        }
        found
    } else if fallback <= size {
        vec![first + fallback - 1]
    } else {
        Vec::new()
    };
    days.sort_unstable();
    days.dedup();
    days
}

fn limits_ok(rule: &Rule, day: i64) -> bool {
    let (_, month, dom) = civil_from_days(day);
    let size = days_in_month(civil_from_days(day).0, month);
    (rule.by_month.is_empty() || rule.by_month.contains(&month))
        && (rule.by_month_day.is_empty()
            || rule
                .by_month_day
                .iter()
                .any(|wanted| *wanted == dom || *wanted == dom - size - 1))
        && (rule.by_day.is_empty() || rule.by_day.iter().any(|(_, wd)| *wd == weekday(day)))
}

struct Base {
    day: i64,
    year: i64,
    month: i64,
    dom: i64,
}

fn period(rule: &Rule, base: &Base, index: i64) -> (i64, Vec<i64>) {
    let step = index * rule.interval;
    match rule.freq {
        Freq::Daily => {
            let day = base.day + step;
            (
                day,
                if limits_ok(rule, day) {
                    vec![day]
                } else {
                    Vec::new()
                },
            )
        }
        Freq::Weekly => {
            let monday = base.day - ((weekday(base.day) as i64 + 6) % 7);
            let start = monday + step * WEEK;
            let mut wanted: Vec<usize> = rule.by_day.iter().map(|(_, wd)| *wd).collect();
            if wanted.is_empty() {
                wanted.push(weekday(base.day));
            }
            let mut days: Vec<i64> = wanted
                .into_iter()
                .map(|wd| start + (wd as i64 + 6) % 7)
                .filter(|day| *day >= base.day && limits_ok(rule, *day))
                .collect();
            days.sort_unstable();
            days.dedup();
            (start, days)
        }
        Freq::Monthly => {
            let total = base.year * 12 + base.month - 1 + step;
            let (year, month) = (total.div_euclid(12), total.rem_euclid(12) + 1);
            let days = if rule.by_month.is_empty() || rule.by_month.contains(&month) {
                month_days(rule, year, month, base.dom)
            } else {
                Vec::new()
            };
            (
                days_from_civil(year, month, 1),
                picked(rule, days)
                    .into_iter()
                    .filter(|day| *day >= base.day)
                    .collect(),
            )
        }
        Freq::Yearly => {
            let year = base.year + step;
            let months = if rule.by_month.is_empty() {
                vec![base.month]
            } else {
                rule.by_month.clone()
            };
            let mut days: Vec<i64> = months
                .into_iter()
                .filter(|month| (1..=12).contains(month))
                .flat_map(|month| month_days(rule, year, month, base.dom))
                .collect();
            days.sort_unstable();
            days.dedup();
            let days = picked(rule, days)
                .into_iter()
                .filter(|day| *day >= base.day)
                .collect();
            (days_from_civil(year, 1, 1), days)
        }
    }
}

fn first_index(rule: &Rule, base: &Base, low_day: i64) -> i64 {
    if rule.count.is_some() {
        return 0;
    }
    let (_, low_month, _) = civil_from_days(low_day);
    let low_year = civil_from_days(low_day).0;
    let gone = match rule.freq {
        Freq::Daily => low_day - base.day,
        Freq::Weekly => (low_day - base.day) / WEEK,
        Freq::Monthly => (low_year * 12 + low_month) - (base.year * 12 + base.month),
        Freq::Yearly => low_year - base.year,
    };
    (gone.div_euclid(rule.interval) - 1).max(0)
}

fn expand(
    rule: &Rule,
    start: Stamp,
    (low, high): (i64, i64),
    until: Option<i64>,
    work: &mut Work,
) -> Result<Vec<i64>, Over> {
    work.own = 0;
    let tod = start.secs.rem_euclid(DAY);
    let day = start.secs.div_euclid(DAY);
    let (year, month, dom) = civil_from_days(day);
    let base = Base {
        day,
        year,
        month,
        dom,
    };
    let mut found = Vec::new();
    let mut emitted = 0i64;
    let mut index = first_index(rule, &base, low.div_euclid(DAY));
    loop {
        work.tick()?;
        let (first, days) = period(rule, &base, index);
        if first * DAY >= high {
            return Ok(found);
        }
        for day in days {
            let at = day * DAY + tod;
            if until.is_some_and(|until| at > until) {
                return Ok(found);
            }
            emitted += 1;
            if rule.count.is_some_and(|count| emitted > count) {
                return Ok(found);
            }
            if at >= low && at < high {
                found.push(at);
            }
        }
        index += 1;
    }
}

#[derive(Default)]
struct Raw {
    uid: String,
    title: String,
    place: String,
    notes: String,
    people: Vec<String>,
    start: Option<Stamp>,
    end: Option<Stamp>,
    length: Option<i64>,
    rule: Option<String>,
    skipped: Vec<Stamp>,
    replaces: Option<Stamp>,
    cancelled: bool,
    private: bool,
    zone_missing: bool,
}

impl Raw {
    fn take(&mut self, line: &Line<'_>, zones: &Zones) {
        let value = line.value;
        match line.name.as_str() {
            "UID" if self.uid.is_empty() => self.uid = value.trim().to_string(),
            "SUMMARY" if self.title.is_empty() => self.title = unescape(value),
            "LOCATION" if self.place.is_empty() => self.place = unescape(value),
            "DESCRIPTION" if self.notes.is_empty() => self.notes = unescape(value),
            "DTSTART" if self.start.is_none() => {
                self.start = stamp(value, line.params, zones);
                self.zone_missing = self.start.is_none() && instant(value).is_some();
            }
            "DTEND" if self.end.is_none() => self.end = stamp(value, line.params, zones),
            "DURATION" if self.length.is_none() => self.length = duration(value),
            "RRULE" if self.rule.is_none() => self.rule = Some(value.to_string()),
            "RECURRENCE-ID" if self.replaces.is_none() => {
                self.replaces = stamp(value, line.params, zones);
            }
            "EXDATE" => {
                let room = MAX_EXDATES.saturating_sub(self.skipped.len());
                self.skipped.extend(
                    value
                        .split(',')
                        .take(room)
                        .filter_map(|item| stamp(item, line.params, zones)),
                );
            }
            "STATUS" => self.cancelled |= value.trim().eq_ignore_ascii_case("CANCELLED"),
            "CLASS" => {
                let class = value.trim().to_ascii_uppercase();
                self.private |= class == "PRIVATE" || class == "CONFIDENTIAL";
            }
            "ATTENDEE" | "ORGANIZER" if self.people.len() < MAX_PEOPLE => {
                self.people.extend(param(line.params, "CN"));
            }
            _ => {}
        }
    }
}

struct Series {
    raw: Raw,
    spans: Vec<(i64, i64)>,
    repeats: bool,
}

struct Reader<'a> {
    zone: Zone<'a>,
    zones: Zones,
    window: (i64, i64),
    work: Work,
    dropped: usize,
    unsupported: usize,
    unzoned: usize,
    series: Vec<Series>,
    replaced: HashMap<String, Vec<Stamp>>,
}

impl Reader<'_> {
    fn utc(&self, at: Stamp) -> i64 {
        match at.clock {
            Clock::Floating => self.zone.to_utc(at.secs),
            Clock::Utc => at.secs,
            Clock::Zoned(index) => self.zones.rules(index).utc_of_wall(at.secs),
        }
    }

    fn wall(&self, utc: i64, clock: Clock) -> i64 {
        match clock {
            Clock::Floating => self.zone.to_local(utc),
            Clock::Utc => utc,
            Clock::Zoned(index) => self.zones.rules(index).wall_of_utc(utc),
        }
    }

    fn local(&self, at: Stamp) -> Stamp {
        if at.all_day {
            return at;
        }
        Stamp {
            secs: self.wall(self.utc(at), Clock::Floating),
            all_day: false,
            clock: Clock::Floating,
        }
    }

    fn in_clock(&self, at: Stamp, clock: Clock) -> i64 {
        if at.all_day {
            at.secs
        } else {
            self.wall(self.utc(at), clock)
        }
    }

    fn between(&self, start: Stamp, end: Stamp) -> i64 {
        if start.all_day || end.all_day {
            end.secs - start.secs
        } else {
            self.utc(end) - self.utc(start)
        }
    }

    fn finish(&mut self, raw: Raw) -> Result<(), String> {
        let Some(start) = raw.start else {
            if raw.zone_missing && !raw.cancelled && !raw.private {
                self.unzoned += 1;
            }
            return Ok(());
        };
        if let Some(replaces) = raw.replaces {
            let replaces = self.local(replaces);
            self.replaced
                .entry(raw.uid.clone())
                .or_default()
                .push(replaces);
        }
        if raw.cancelled || raw.private {
            return Ok(());
        }
        let length = match (raw.end.map(|end| self.between(start, end)), raw.length) {
            (Some(length), _) if length > 0 => length,
            (_, Some(length)) if length > 0 => length,
            _ if start.all_day => DAY,
            _ => 0,
        }
        .min(MAX_LENGTH);
        let (from, to) = self.window;
        let rule = match raw.rule.as_deref().map(|text| rule(text, false)) {
            Some(Some(rule)) => Some(rule),
            Some(None) => {
                self.unsupported += 1;
                return Ok(());
            }
            None => None,
        };
        let starts = match &rule {
            Some(rule) => {
                let bound = |local: i64| {
                    let at = Stamp {
                        secs: local,
                        all_day: start.all_day,
                        clock: Clock::Floating,
                    };
                    self.in_clock(at, start.clock)
                };
                let until = rule.until.map(|until| {
                    self.in_clock(until, start.clock) + if until.all_day { DAY - 1 } else { 0 }
                });
                let window = (bound(from - length) - DAY, bound(to) + DAY);
                expand(rule, start, window, until, &mut self.work)
                    .unwrap_or_else(|_| vec![start.secs])
            }
            None => vec![start.secs],
        };
        let skipped: Vec<Stamp> = raw.skipped.iter().map(|gone| self.local(*gone)).collect();
        let spans: Vec<(i64, i64)> = starts
            .into_iter()
            .map(|at| self.local(Stamp { secs: at, ..start }).secs)
            .filter(|at| !skipped.iter().any(|gone| gone.matches(*at)))
            .map(|at| (at, at + length))
            .filter(|(at, end)| *at < to && (*end).max(*at + 1) > from)
            .collect();
        if spans.is_empty() {
            return Ok(());
        }
        if self.series.len() >= MAX_SERIES {
            self.dropped += 1;
            return Ok(());
        }
        self.series.push(Series {
            raw,
            spans,
            repeats: rule.is_some(),
        });
        Ok(())
    }

    fn skipped_line(&self) -> Option<String> {
        let parts: Vec<String> = [
            (
                self.unsupported,
                "may have been skipped, repeat rule not supported",
            ),
            (self.unzoned, "skipped, time zone not defined in the file"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, why)| {
            format!(
                "{count} {} {why}",
                if count == 1 { "event" } else { "events" }
            )
        })
        .collect();
        (!parts.is_empty()).then(|| format!("calendar: {}", parts.join("; ")))
    }
}

fn unfolded(text: &str, mut each: impl FnMut(&str) -> Result<(), String>) -> Result<(), String> {
    let mut line = String::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t']) {
            if line.len() < MAX_LINE {
                line.extend(rest.chars().take(MAX_LINE - line.len()));
            }
            continue;
        }
        if !line.is_empty() {
            each(&line)?;
        }
        line.clear();
        line.extend(raw.chars().take(MAX_LINE));
    }
    if line.is_empty() {
        return Ok(());
    }
    each(&line)
}

pub fn read_calendar(text: &str, now: i64, zone: Zone<'_>) -> Result<Vec<Entry>, String> {
    if text.len() > MAX_ICS_BYTES {
        return Err("The calendar file is larger than 16 MB, so Pith did not read it.".into());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let local = zone.to_local(now);
    let from = (local.div_euclid(DAY) - CALENDAR_BACK_DAYS) * DAY;
    let to = (local.div_euclid(DAY) + CALENDAR_AHEAD_DAYS + 1) * DAY;
    let mut reader = Reader {
        zone,
        zones: Zones::read(text, to + ZONE_REACH_DAYS * DAY),
        window: (from, to),
        work: Work { steps: 0, own: 0 },
        dropped: 0,
        unsupported: 0,
        unzoned: 0,
        series: Vec::new(),
        replaced: HashMap::new(),
    };
    let (mut current, mut nested, mut saw_calendar) = (None::<Raw>, 0u32, false);
    unfolded(text, |line| {
        let Some(line) = split_line(line) else {
            return Ok(());
        };
        let kind = line.value.trim().to_ascii_uppercase();
        match (line.name.as_str(), kind.as_str()) {
            ("BEGIN", "VCALENDAR") => saw_calendar = true,
            ("BEGIN", "VEVENT") => {
                saw_calendar = true;
                current = Some(Raw::default());
                nested = 0;
            }
            ("END", "VEVENT") => {
                if let Some(raw) = current.take() {
                    reader.finish(raw)?;
                }
            }
            ("BEGIN", _) if current.is_some() => nested += 1,
            ("END", _) if current.is_some() => nested = nested.saturating_sub(1),
            _ if nested == 0 => {
                if let Some(raw) = current.as_mut() {
                    raw.take(&line, &reader.zones);
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    if !saw_calendar {
        return Err("That file is not a calendar. Choose a .ics file.".into());
    }
    if reader.dropped > 0 {
        log(&format!(
            "calendar: {} events skipped, too many in the next two weeks",
            reader.dropped
        ));
    }
    if let Some(line) = reader.skipped_line() {
        log(&line);
    }
    let mut spans: Vec<(i64, i64, usize)> = Vec::new();
    for (index, series) in reader.series.iter().enumerate() {
        let replaced = reader.replaced.get(&series.raw.uid);
        for (at, end) in &series.spans {
            let moved = series.repeats
                && !series.raw.uid.is_empty()
                && replaced.is_some_and(|known| known.iter().any(|gone| gone.matches(*at)));
            if !moved {
                spans.push((*at, *end, index));
            }
        }
    }
    spans.sort_unstable();
    spans.truncate(MAX_ENTRIES);
    Ok(spans
        .into_iter()
        .map(|(at, _, index)| {
            let raw = &reader.series[index].raw;
            let all_day = raw.start.is_some_and(|start| start.all_day);
            appointment_entry(
                Kind::Calendar,
                &Appointment {
                    title: raw.title.clone(),
                    start: at,
                    all_day,
                    place: raw.place.clone(),
                    people: raw.people.clone(),
                    notes: raw.notes.clone(),
                },
                zone,
            )
        })
        .collect())
}
