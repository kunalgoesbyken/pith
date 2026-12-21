use super::clock::Zone;
use super::{
    Entry, Kind, MAX_TEXT_CHARS, MAX_TITLE_CHARS, clock_label, day_label, plain_text, public_only,
    tidy,
};
use crate::recent::looks_confidential;

const MAX_PEOPLE: usize = 5;
const MAX_NOTE_LINES: usize = 6;
const NOTE_LINE_CHARS: usize = 200;
const PLACE_CHARS: usize = 80;
const NAME_CHARS: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appointment {
    pub title: String,
    pub start: i64,
    pub all_day: bool,
    pub place: String,
    pub people: Vec<String>,
    pub notes: String,
}

fn people_line(people: &[String]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for person in people {
        let name = tidy(person, NAME_CHARS);
        let known = names.iter().any(|kept| kept.eq_ignore_ascii_case(&name));
        if !name.is_empty() && !known {
            names.push(name);
        }
        if names.len() == MAX_PEOPLE {
            break;
        }
    }
    let last = names.pop()?;
    if names.is_empty() {
        return Some(format!("With {last}"));
    }
    Some(format!("With {} and {last}", names.join(", ")))
}

fn note_lines(notes: &str) -> Vec<String> {
    plain_text(notes)
        .lines()
        .map(|line| tidy(line, NOTE_LINE_CHARS))
        .filter(|line| !line.is_empty() && !looks_confidential(line))
        .take(MAX_NOTE_LINES)
        .collect()
}

pub fn appointment_entry(kind: Kind, appointment: &Appointment, zone: Zone<'_>) -> Entry {
    let title = public_only(tidy(&appointment.title, MAX_TITLE_CHARS));
    let title = if title.is_empty() {
        "Event".to_string()
    } else {
        title
    };
    let mut when = day_label(appointment.start);
    if !appointment.all_day {
        when.push_str(" at ");
        when.push_str(&clock_label(appointment.start));
    }
    let mut lines = vec![title.clone(), when];
    let place = public_only(tidy(&appointment.place, PLACE_CHARS));
    if !place.is_empty() {
        lines.push(format!("At {place}"));
    }
    lines.extend(people_line(&appointment.people));
    lines.extend(note_lines(&appointment.notes));
    let text: String = lines.join("\n").chars().take(MAX_TEXT_CHARS).collect();
    Entry {
        kind,
        title,
        text,
        at: u64::try_from(zone.to_utc(appointment.start)).unwrap_or_default(),
    }
}
