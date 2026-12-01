use std::collections::HashSet;

pub const MAX_LINES: usize = 40;
pub const MAX_LINE_CHARS: usize = 160;

const BREAKS: [char; 2] = ['\r', '\n'];
const FENCE: &str = "```";
const BULLETS: [char; 3] = ['-', '*', '\u{2022}'];
const MAX_NUMBER_MARKER_DIGITS: usize = 3;
const DATE_CLOSE: &str = "] - ";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tidied {
    pub lines: Vec<String>,
    pub overlong: usize,
    pub over_limit: usize,
}

fn collapse(line: &str) -> String {
    line.split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_bullet(line: &str) -> &str {
    let mut chars = line.chars();
    match chars.next() {
        Some(first)
            if BULLETS.contains(&first) && chars.as_str().starts_with(char::is_whitespace) =>
        {
            chars.as_str().trim_start()
        }
        _ => line,
    }
}

fn strip_number(line: &str) -> &str {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = &line[digits..];
    match rest.strip_prefix(['.', ')']) {
        Some(after)
            if (1..=MAX_NUMBER_MARKER_DIGITS).contains(&digits) && after.starts_with(' ') =>
        {
            after.trim_start()
        }
        _ => line,
    }
}

fn strip_date(line: &str) -> &str {
    if !line.starts_with('[') {
        return line;
    }
    line.split_once(DATE_CLOSE)
        .map_or(line, |(_, memory)| memory.trim_start())
}

fn unmarked(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.starts_with(FENCE) {
        return None;
    }
    Some(strip_date(strip_number(strip_bullet(line))))
}

fn tidy<'a>(lines: impl Iterator<Item = &'a str>, existing: &[String]) -> Tidied {
    let mut seen: HashSet<String> = existing.iter().map(|line| line.to_lowercase()).collect();
    let room = MAX_LINES.saturating_sub(existing.len());
    let mut tidied = Tidied::default();
    for line in lines {
        let line = collapse(line);
        if line.is_empty() {
            continue;
        }
        if line.chars().count() > MAX_LINE_CHARS {
            tidied.overlong += 1;
        } else if seen.contains(&line.to_lowercase()) {
            continue;
        } else if tidied.lines.len() == room {
            tidied.over_limit += 1;
        } else {
            seen.insert(line.to_lowercase());
            tidied.lines.push(line);
        }
    }
    tidied
}

impl Tidied {
    pub fn typed(text: &str) -> Self {
        tidy(text.split(BREAKS), &[])
    }

    pub fn imported(text: &str, existing: &[String]) -> Self {
        tidy(text.split(BREAKS).filter_map(unmarked), existing)
    }
}
