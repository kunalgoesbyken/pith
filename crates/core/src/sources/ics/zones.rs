use std::collections::HashMap;

use super::{Clock, DAY, HOUR, MINUTE, Stamp, Work, expand, instant, rule, split_line, unfolded};

const MAX_ZONES: usize = 100;
const MAX_OBSERVANCES: usize = 256;
const MAX_ONSETS: usize = 20_000;
const MAX_OFFSET: i64 = 18 * HOUR;

struct Move {
    utc: i64,
    wall: i64,
    from: i64,
    to: i64,
}

pub(super) struct Rules(Vec<Move>);

impl Rules {
    fn offset_before(&self, count: usize) -> i64 {
        match count.checked_sub(1) {
            Some(last) => self.0[last].to,
            None => self.0[0].from,
        }
    }

    pub(super) fn wall_of_utc(&self, utc: i64) -> i64 {
        let known = self.0.partition_point(|step| step.utc <= utc);
        utc + self.offset_before(known)
    }

    pub(super) fn utc_of_wall(&self, wall: i64) -> i64 {
        let known = self.0.partition_point(|step| step.wall <= wall);
        let offset = match known.checked_sub(1).map(|last| &self.0[last]) {
            Some(step) if wall < step.wall + (step.to - step.from) => step.from,
            _ => self.offset_before(known),
        };
        wall - offset
    }
}

#[derive(Default)]
pub(super) struct Zones {
    names: HashMap<String, usize>,
    rules: Vec<Rules>,
}

impl Zones {
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.names.get(name).copied()
    }

    pub(super) fn rules(&self, index: usize) -> &Rules {
        &self.rules[index]
    }

    pub(super) fn read(text: &str, limit: i64) -> Self {
        let mut zones = Self::default();
        let mut work = Work { steps: 0, own: 0 };
        let (mut draft, mut open) = (None::<Draft>, None::<Observance>);
        let _ = unfolded(text, |line| {
            let Some(line) = split_line(line) else {
                return Ok(());
            };
            let value = line.value.trim();
            let kind = value.to_ascii_uppercase();
            match (line.name.as_str(), kind.as_str()) {
                ("BEGIN", "VTIMEZONE") => draft = Some(Draft::default()),
                ("END", "VTIMEZONE") => {
                    if let Some(done) = draft.take() {
                        zones.add(done, limit, &mut work);
                    }
                }
                ("BEGIN", "STANDARD" | "DAYLIGHT") if draft.is_some() => {
                    open = Some(Observance::default());
                }
                ("END", "STANDARD" | "DAYLIGHT") => {
                    if let (Some(done), Some(zone)) = (open.take(), draft.as_mut()) {
                        zone.observances.push(done);
                    }
                }
                _ => match (open.as_mut(), draft.as_mut()) {
                    (Some(observance), _) => observance.take(&line.name, value),
                    (None, Some(zone)) if line.name == "TZID" && zone.name.is_empty() => {
                        zone.name = value.to_string();
                    }
                    _ => {}
                },
            }
            Ok(())
        });
        zones
    }

    fn add(&mut self, draft: Draft, limit: i64, work: &mut Work) {
        if draft.name.is_empty()
            || self.names.contains_key(&draft.name)
            || self.rules.len() >= MAX_ZONES
        {
            return;
        }
        if let Some(rules) = draft.rules(limit, work) {
            self.names.insert(draft.name, self.rules.len());
            self.rules.push(rules);
        }
    }
}

#[derive(Default)]
struct Draft {
    name: String,
    observances: Vec<Observance>,
}

#[derive(Default)]
struct Observance {
    start: Option<i64>,
    from: Option<i64>,
    to: Option<i64>,
    rule: Option<String>,
    extra: Vec<i64>,
}

fn utc_offset(value: &str) -> Option<i64> {
    let (sign, digits) = match value.as_bytes().first()? {
        b'+' => (1, &value[1..]),
        b'-' => (-1, &value[1..]),
        _ => return None,
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |range: std::ops::Range<usize>| digits.get(range)?.parse::<i64>().ok();
    let seconds = part(0..2)? * HOUR + part(2..4)? * MINUTE + part(4..6).unwrap_or(0);
    (seconds <= MAX_OFFSET).then_some(sign * seconds)
}

impl Observance {
    fn take(&mut self, name: &str, value: &str) {
        match name {
            "DTSTART" => self.start = instant(value).map(|at| at.secs),
            "TZOFFSETFROM" => self.from = utc_offset(value),
            "TZOFFSETTO" => self.to = utc_offset(value),
            "RRULE" => self.rule = Some(value.to_string()),
            "RDATE" => self
                .extra
                .extend(value.split(',').filter_map(instant).map(|at| at.secs)),
            _ => {}
        }
    }

    fn onsets(&self, start: i64, from: i64, limit: i64, work: &mut Work) -> Option<Vec<i64>> {
        let mut onsets = match &self.rule {
            Some(text) => {
                let rule = rule(text, true)?;
                let until = rule.until.map(|stamp| match stamp.clock {
                    Clock::Utc => stamp.secs + from,
                    _ if stamp.all_day => stamp.secs + DAY - 1,
                    _ => stamp.secs,
                });
                let first = Stamp {
                    secs: start,
                    all_day: false,
                    clock: Clock::Floating,
                };
                expand(&rule, first, (start, limit), until, work).ok()?
            }
            None => vec![start],
        };
        onsets.extend(self.extra.iter().copied().filter(|at| *at < limit));
        Some(onsets)
    }
}

impl Draft {
    fn rules(&self, limit: i64, work: &mut Work) -> Option<Rules> {
        if self.observances.len() > MAX_OBSERVANCES {
            return None;
        }
        let mut moves = Vec::new();
        for observance in &self.observances {
            let (start, from, to) = (observance.start?, observance.from?, observance.to?);
            for wall in observance.onsets(start, from, limit, work)? {
                moves.push(Move {
                    utc: wall - from,
                    wall,
                    from,
                    to,
                });
            }
            if moves.len() > MAX_ONSETS {
                return None;
            }
        }
        moves.sort_unstable_by_key(|step| step.utc);
        moves.dedup_by_key(|step| step.utc);
        (!moves.is_empty()).then_some(Rules(moves))
    }
}
