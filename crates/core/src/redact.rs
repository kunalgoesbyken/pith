use std::path::{Path, PathBuf};

pub(crate) const HIDDEN: &str = "(hidden)";
const BACKSLASH: char = '\\';
const DOUBLED: &str = "\\\\";
const VERBATIM: &str = "\\\\?\\";

pub fn hide_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_string();
    }
    let (lower_text, lower_needle) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let mut hidden = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = lower_text[from..].find(&lower_needle) {
        hidden.push_str(&text[from..from + found]);
        hidden.push_str(with);
        from += found + needle.len();
    }
    hidden.push_str(&text[from..]);
    hidden
}

fn hide_all(text: &str, needles: Vec<String>, with: &str) -> String {
    let mut needles: Vec<String> = needles.into_iter().filter(|n| !n.is_empty()).collect();
    needles.sort_by_key(|needle| std::cmp::Reverse(needle.len()));
    needles.iter().fold(text.to_string(), |text, needle| {
        hide_ignoring_case(&text, needle, with)
    })
}

fn url_parts(url: &str) -> Vec<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let (authority, path) = rest
        .find('/')
        .map_or((rest, ""), |slash| rest.split_at(slash));
    let (userinfo, host_port) = authority
        .rsplit_once('@')
        .map_or(("", authority), |(userinfo, host)| (userinfo, host));
    let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
    let host = match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_port,
    };
    let path = path.trim_matches('/');
    [
        url, rest, authority, userinfo, user, password, host_port, host, path,
    ]
    .iter()
    .map(|part| part.to_string())
    .chain(path.split('/').map(str::to_string))
    .collect()
}

pub fn hide_remote(text: &str, url: &str) -> String {
    hide_all(text, url_parts(url), HIDDEN)
}

fn path_forms(path: &Path) -> Vec<String> {
    let plain = path.to_string_lossy().into_owned();
    let bare = plain.strip_prefix(VERBATIM).unwrap_or(&plain).to_string();
    [bare.clone(), format!("{VERBATIM}{bare}")]
        .into_iter()
        .flat_map(|form| {
            [
                form.replace(BACKSLASH, "/"),
                form.replace(BACKSLASH, DOUBLED),
                form,
            ]
        })
        .collect()
}

pub fn hide_paths(text: &str, paths: &[PathBuf]) -> String {
    let forms = paths.iter().flat_map(|path| path_forms(path)).collect();
    hide_all(text, forms, HIDDEN)
}
