use super::Config;

const TOOLTIP_UNITS: usize = 127;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    ThisPc,
    Server(String),
}

struct Remote<'a> {
    secure: bool,
    host: &'a str,
}

fn remote(url: &str) -> Option<Remote<'_>> {
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let (secure, rest) = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(rest), _) => (true, rest),
        (None, Some(rest)) => (false, rest),
        (None, None) => return None,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    (!host.is_empty()).then_some(Remote { secure, host })
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

pub(super) fn is_private_remote(url: &str) -> bool {
    remote(url).is_some_and(|remote| remote.secure || is_loopback(remote.host))
}

impl Config {
    pub fn reach(&self) -> Reach {
        match self.remote_url.as_deref().and_then(remote) {
            Some(remote) if !is_loopback(remote.host) => Reach::Server(remote.host.to_string()),
            _ => Reach::ThisPc,
        }
    }
}

impl Reach {
    pub fn promise(&self) -> String {
        match self {
            Reach::ThisPc => {
                "Finishes your sentences as you type, on this PC. Your text never leaves it.".into()
            }
            Reach::Server(host) => format!(
                "Finishes your sentences as you type, using the server at {host}. The text before the caret is sent there."
            ),
        }
    }

    pub fn footer(&self) -> String {
        match self {
            Reach::ThisPc => "Runs on this PC. Your text never leaves it.".into(),
            Reach::Server(host) => format!("Sends the text before the caret to {host}."),
        }
    }

    pub fn tooltip(&self) -> String {
        let full = match self {
            Reach::ThisPc => "Pith \u{b7} local only, your text stays on this PC".to_string(),
            Reach::Server(host) => format!("Pith \u{b7} sends text to {host}"),
        };
        if full.encode_utf16().count() <= TOOLTIP_UNITS {
            return full;
        }
        let mut shown = String::new();
        for c in full.chars() {
            if shown.encode_utf16().count() + c.len_utf16() + 1 > TOOLTIP_UNITS {
                break;
            }
            shown.push(c);
        }
        shown.push('\u{2026}');
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(host: &str) -> Reach {
        Reach::Server(host.into())
    }

    #[test]
    fn server_copy_names_the_host_and_never_claims_local() {
        let reach = server("api.example.com");
        for text in [reach.promise(), reach.footer(), reach.tooltip()] {
            assert!(text.contains("api.example.com"), "{text}");
            assert!(!text.contains("never leaves"), "{text}");
            assert!(!text.contains("stays on this PC"), "{text}");
        }
    }

    #[test]
    fn a_long_host_is_cut_to_fit_the_tray_tooltip() {
        for host in [
            "a".repeat(253),
            "\u{1f600}".repeat(120),
            "\u{4e2d}".repeat(200),
        ] {
            let text = server(&host).tooltip();
            assert!(text.encode_utf16().count() <= TOOLTIP_UNITS, "{text}");
            assert!(text.ends_with('\u{2026}'));
        }
    }

    #[test]
    fn reach_names_the_server_only_when_text_leaves_the_pc() {
        for (url, expected) in [
            (None, Reach::ThisPc),
            (Some("http://localhost:8080/v1"), Reach::ThisPc),
            (Some("http://127.0.0.1:8080"), Reach::ThisPc),
            (Some("https://[::1]/v1"), Reach::ThisPc),
            (Some("https://LOCALHOST"), Reach::ThisPc),
            (
                Some("https://example.com/v1"),
                Reach::Server("example.com".into()),
            ),
            (
                Some("https://key@api.example.com:8443/v1"),
                Reach::Server("api.example.com".into()),
            ),
            (
                Some("https://[2001:db8::1]/v1"),
                Reach::Server("2001:db8::1".into()),
            ),
            (
                Some("https://localhost.example.com"),
                Reach::Server("localhost.example.com".into()),
            ),
        ] {
            let config = Config {
                remote_url: url.map(str::to_string),
                ..Config::default()
            };
            assert_eq!(config.reach(), expected, "{url:?}");
        }
    }
}
