#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Web(String),
    Path(String),
}

const WEBCAL: &str = "webcal://";
const HTTPS: &str = "https://";
pub(super) const MAX_LINK_CHARS: usize = 2048;

pub fn parse_link(text: &str) -> Result<Option<Link>, String> {
    let text = text.trim().trim_matches('"').trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > MAX_LINK_CHARS || text.chars().any(char::is_control) {
        return Err("That link is not valid.".into());
    }
    let lowered = text.to_ascii_lowercase();
    let secure = if let Some(rest) = lowered.strip_prefix(WEBCAL) {
        Some(format!("{HTTPS}{}", &text[text.len() - rest.len()..]))
    } else if lowered.starts_with(HTTPS) {
        Some(text.to_string())
    } else {
        None
    };
    if let Some(url) = secure {
        let host = url[HTTPS.len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        let valid = !host.is_empty() && !url.chars().any(char::is_whitespace);
        return if valid {
            Ok(Some(Link::Web(url)))
        } else {
            Err("That link is not valid.".into())
        };
    }
    if lowered.starts_with("http://") {
        return Err("Use the private https address of the calendar, not an http one.".into());
    }
    if text.contains("://") {
        return Err("Paste a .ics file path or a private https calendar link.".into());
    }
    Ok(Some(Link::Path(text.to_string())))
}
