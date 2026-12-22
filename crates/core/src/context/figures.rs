use std::collections::HashSet;
use std::ops::Range;

use crate::LINE_BREAKS;

pub const FIGURE_SURE_LOGPROB: f32 = -0.1;

fn joins_figures(c: char) -> bool {
    matches!(c, '.' | ',' | ':' | '/' | '-' | '\u{2013}')
}

pub fn figures(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, first)) = chars.next() {
        if !first.is_numeric() {
            continue;
        }
        let mut end = start + first.len_utf8();
        while let Some(&(at, next)) = chars.peek() {
            let joined = joins_figures(next)
                && text[at + next.len_utf8()..]
                    .chars()
                    .next()
                    .is_some_and(char::is_numeric);
            if !next.is_numeric() && !joined {
                break;
            }
            chars.next();
            if next.is_numeric() {
                end = at + next.len_utf8();
            }
        }
        found.push(start..end);
    }
    found
}

fn is_list_marker(text: &str, figure: &Range<usize>) -> bool {
    let line = text[..figure.start].rsplit(LINE_BREAKS).next();
    line.is_some_and(|line| line.trim().is_empty()) && text[figure.end..].starts_with(['.', ')'])
}

pub fn invented_figure(text: &str, before: &str, support: &str) -> Option<usize> {
    if !text.chars().any(char::is_numeric) {
        return None;
    }
    let all = format!("{before}{text}");
    let known: HashSet<&str> = figures(support)
        .into_iter()
        .map(|range| &support[range])
        .collect();
    figures(&all)
        .into_iter()
        .filter(|range| range.end > before.len())
        .find(|range| !is_list_marker(&all, range) && !known.contains(&all[range.clone()]))
        .map(|range| range.start.saturating_sub(before.len()))
}
