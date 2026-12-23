use super::nearby::{echo_tail, echoes, plain, repeats};

const MAX_TITLE_CHARS: usize = 200;
pub(crate) const SEPARATORS: [&str; 4] = [" - ", " \u{2013} ", " \u{2014} ", " | "];

pub fn key(raw: &str) -> String {
    let capped: String = raw.chars().take(MAX_TITLE_CHARS).collect();
    clean(&capped, "")
}

pub fn whole(raw: &str) -> String {
    plain(&raw.chars().take(MAX_TITLE_CHARS).collect::<String>())
}

pub(crate) fn clean(title: &str, before: &str) -> String {
    let title = title.trim();
    let leads = SEPARATORS
        .iter()
        .any(|separator| title.starts_with(separator.trim_start()));
    let end = SEPARATORS
        .iter()
        .filter_map(|separator| title.find(separator))
        .min()
        .unwrap_or(title.len());
    let end = if leads { 0 } else { end };
    let head = plain(&title[..end]);
    let folded = head.to_lowercase();
    let tail = echo_tail(&plain(before));
    if folded.is_empty() || repeats(&tail, &folded) || echoes(&folded, &tail) {
        String::new()
    } else {
        head
    }
}
