use crate::context::nearby::plain;
use crate::context::title::SEPARATORS;
use crate::{Config, FieldSnapshot};

const GREETINGS: [&str; 7] = ["hi", "hey", "hello", "dear", "hiya", "hola", "hallo"];
const GROUP_WORDS: [&str; 12] = [
    "all",
    "everyone",
    "everybody",
    "team",
    "there",
    "folks",
    "guys",
    "friends",
    "both",
    "again",
    "sir",
    "madam",
];
const TERMINATORS: [char; 3] = [',', '!', ':'];
const NAME_JOINERS: [char; 3] = ['\'', '-', '\u{2019}'];
const GROUP_MARKS: [char; 5] = [',', '+', '#', '@', '|'];
const MAX_NAME_WORDS: usize = 2;
const MIN_WORD_CHARS: usize = 2;
const MAX_KEY_CHARS: usize = 40;
const SLACK: &str = "slack";
const SLACK_DM: &str = "(DM)";
const TEAMS: &str = "microsoft teams";
const TEAMS_CHAT: &str = "chat";
const DISCORD: &str = "discord";
const DISCORD_DM: char = '@';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient(String);

fn segments(title: &str) -> Vec<&str> {
    SEPARATORS.iter().fold(vec![title], |parts, separator| {
        parts
            .into_iter()
            .flat_map(|part| part.split(*separator))
            .map(str::trim)
            .collect()
    })
}

fn slack_dm<'a>(parts: &[&'a str]) -> Option<&'a str> {
    parts
        .iter()
        .any(|part| part.eq_ignore_ascii_case(SLACK))
        .then_some(())?;
    let head = parts
        .first()?
        .trim_start_matches(|c: char| !c.is_alphanumeric());
    head.strip_suffix(SLACK_DM).map(str::trim_end)
}

fn teams_chat<'a>(parts: &[&'a str]) -> Option<&'a str> {
    match parts {
        [chat, name, site, ..]
            if chat.eq_ignore_ascii_case(TEAMS_CHAT) && site.eq_ignore_ascii_case(TEAMS) =>
        {
            Some(name)
        }
        _ => None,
    }
}

fn discord_dm<'a>(parts: &[&'a str]) -> Option<&'a str> {
    match parts {
        [name, site, ..] if site.eq_ignore_ascii_case(DISCORD) => name.strip_prefix(DISCORD_DM),
        _ => None,
    }
}

fn is_name_word(word: &str) -> bool {
    word.chars().count() >= MIN_WORD_CHARS
        && word
            .chars()
            .all(|c| c.is_alphabetic() || NAME_JOINERS.contains(&c))
        && word.chars().next().is_some_and(char::is_uppercase)
        && !GROUP_WORDS.contains(&word.to_lowercase().as_str())
}

impl Recipient {
    pub fn from_key(key: &str) -> Option<Self> {
        Self::person(key)
    }

    pub fn key(&self) -> &str {
        &self.0
    }

    pub fn label(&self) -> String {
        self.words()
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn of(field: &FieldSnapshot, config: &Config) -> Option<Self> {
        if !config.uses_people() || field.private_window {
            return None;
        }
        Self::merge(field.chat_with.clone(), Self::from_greeting(&field.before))
    }

    pub(crate) fn from_title(title: &str) -> Option<Self> {
        let parts = segments(title);
        let name = slack_dm(&parts)
            .or_else(|| teams_chat(&parts))
            .or_else(|| discord_dm(&parts))?;
        Self::person(name)
    }

    fn from_greeting(before: &str) -> Option<Self> {
        let text = before.trim_start();
        let (line, ended) = match text.split_once('\n') {
            Some((line, _)) => (line, true),
            None => (text, false),
        };
        let mut tokens = line.split_whitespace();
        if !GREETINGS.contains(&tokens.next()?.to_lowercase().as_str()) {
            return None;
        }
        let mut name: Vec<&str> = Vec::new();
        for token in tokens {
            let (word, closed) = match token.strip_suffix(TERMINATORS) {
                Some(word) => (word, true),
                None => (token, false),
            };
            if name.len() == MAX_NAME_WORDS || !is_name_word(word) {
                return None;
            }
            name.push(word);
            if closed {
                return Self::person(&name.join(" "));
            }
        }
        ended.then(|| Self::person(&name.join(" "))).flatten()
    }

    fn person(name: &str) -> Option<Self> {
        let key = plain(name).to_lowercase();
        let sound =
            !key.is_empty() && key.chars().count() <= MAX_KEY_CHARS && !key.contains(GROUP_MARKS);
        sound.then_some(Self(key))
    }

    fn merge(chat: Option<Self>, greeting: Option<Self>) -> Option<Self> {
        match (chat, greeting) {
            (Some(chat), Some(greeting)) => {
                let (longer, shorter) = if chat.words().count() >= greeting.words().count() {
                    (chat, greeting)
                } else {
                    (greeting, chat)
                };
                longer.extends(&shorter).then_some(longer)
            }
            (chat, greeting) => chat.or(greeting),
        }
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        self.0.split(' ')
    }

    fn extends(&self, other: &Self) -> bool {
        self.words().zip(other.words()).all(|(a, b)| a == b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn greeted(before: &str) -> Option<String> {
        Recipient::from_greeting(before).map(|r| r.key().to_string())
    }

    fn titled(title: &str) -> Option<String> {
        Recipient::from_title(title).map(|r| r.key().to_string())
    }

    fn some(key: &str) -> Option<String> {
        Some(key.to_string())
    }

    #[test]
    fn greeting_matrix() {
        for (before, expected) in [
            ("Hi Priya, thanks", some("priya")),
            ("hey Priya!", some("priya")),
            ("Hey Priya! are you free", some("priya")),
            ("Hello Priya Sharma,", some("priya sharma")),
            ("Dear Anne-Marie:", some("anne-marie")),
            ("  Hi Priya, ", some("priya")),
            ("Hi Pri", None),
            ("Hi Priya thanks for", None),
            ("Hi team,", None),
            ("Hi All,", None),
            ("Hi everyone,", None),
            ("Hi there,", None),
            ("hi priya,", None),
            ("Hi Priya and Rahul,", None),
            ("Hi A B C,", None),
            ("Hi Priya\nthanks", some("priya")),
            ("Hi Priya", None),
            ("Hi", None),
            ("Thanks Priya, see you", None),
            ("Notes:\nHi Priya,", None),
            ("Hi Priya1,", None),
            ("Hi Priya,thanks", None),
            ("Hi __proto__,", None),
            ("Hi Constructor,", some("constructor")),
            ("Hi Priya Sharma Rao,", None),
        ] {
            assert_eq!(greeted(before), expected, "{before:?}");
        }
    }

    #[test]
    fn greeting_names_stay_within_the_key_length() {
        let long = "Abcdefghij".repeat(5);
        assert_eq!(greeted(&format!("Hi {long},")), None);
    }

    #[test]
    fn title_matrix() {
        for (title, expected) in [
            ("Priya Sharma (DM) - Acme - Slack", some("priya sharma")),
            ("* Priya (DM) - Acme - Slack", some("priya")),
            (
                "Priya (DM) - Acme - 2 new items - Slack - Google Chrome",
                some("priya"),
            ),
            ("#design-team | Acme - Slack", None),
            ("Priya, Rahul (DM) - Acme - Slack", None),
            ("Priya (DM) - Acme", None),
            (
                "Chat | Priya Sharma | Microsoft Teams",
                some("priya sharma"),
            ),
            ("Chat | Priya, Rahul | Microsoft Teams", None),
            ("Calendar | Microsoft Teams", None),
            ("General | Team | Microsoft Teams", None),
            ("@priya - Discord", some("priya")),
            ("#general | Server - Discord", None),
            ("Re: contract - me@gmail.com - Gmail", None),
            ("Inbox (3) - me@gmail.com - Gmail", None),
            ("Mail - Kunal - Outlook", None),
            ("WhatsApp", None),
            ("", None),
        ] {
            assert_eq!(titled(title), expected, "{title:?}");
        }
    }

    fn field(title: &str, before: &str) -> FieldSnapshot {
        FieldSnapshot {
            app: "slack".into(),
            before: before.into(),
            chat_with: Recipient::from_title(title),
            ..Default::default()
        }
    }

    fn config(on: bool) -> Config {
        Config {
            style_memory: true,
            people_memory: on,
            ..Config::default()
        }
    }

    #[test]
    fn title_and_greeting_must_name_the_same_person() {
        let slack = "Priya (DM) - Acme - Slack";
        for (title, before, expected) in [
            (slack, "Hi Priya, ", some("priya")),
            (slack, "Hi Rahul, ", None),
            (
                "Priya Sharma (DM) - Acme - Slack",
                "Hi Priya, ",
                some("priya sharma"),
            ),
            (slack, "Hi Priya Sharma, ", some("priya sharma")),
            (slack, "Hi Priyanka, ", None),
            (slack, "ok sounds good", some("priya")),
            ("Acme - Slack", "Hi Priya, ", some("priya")),
            ("Acme - Slack", "ok sounds good", None),
        ] {
            let found = Recipient::of(&field(title, before), &config(true));
            assert_eq!(
                found.map(|r| r.key().to_string()),
                expected,
                "{title:?} {before:?}"
            );
        }
    }

    #[test]
    fn nothing_is_found_unless_people_and_style_are_on() {
        let field = field("Priya (DM) - Acme - Slack", "Hi Priya, ");
        assert_eq!(Recipient::of(&field, &config(false)), None);
        let style_off = Config {
            style_memory: false,
            people_memory: true,
            ..Config::default()
        };
        assert_eq!(Recipient::of(&field, &style_off), None);
    }

    #[test]
    fn password_and_blocked_fields_never_carry_a_person() {
        let parts = |app: &str, is_password: bool| crate::FieldParts {
            field_id: 1,
            app: Some(app.into()),
            window_title: "Priya (DM) - Acme - Slack".into(),
            surrounding: Some(crate::Surrounding {
                before: "Hi Priya, ".into(),
                after: String::new(),
            }),
            has_selection: false,
            is_password,
            composing: false,
            private_window: false,
            language: None,
            placement: None,
            style: Default::default(),
            after_color: None,
            nearby: Vec::new(),
        };
        let blocking = Config {
            blocked_apps: vec!["vault".into()],
            ..config(true)
        };
        let plain = FieldSnapshot::from_parts(&blocking, parts("slack", false));
        assert_eq!(
            Recipient::of(&plain, &blocking),
            Recipient::from_key("priya")
        );
        for (app, is_password) in [("slack", true), ("vault", false)] {
            let field = FieldSnapshot::from_parts(&blocking, parts(app, is_password));
            assert_eq!(field.chat_with, None);
            assert_eq!(Recipient::of(&field, &blocking), None);
        }
    }

    #[test]
    fn private_windows_never_carry_a_person() {
        let field = FieldSnapshot {
            private_window: true,
            ..field("Priya (DM) - Acme - Slack", "Hi Priya, ")
        };
        assert_eq!(Recipient::of(&field, &config(true)), None);
    }

    #[test]
    fn keys_round_trip_and_reject_unsafe_names() {
        let priya = Recipient::from_key("Priya  Sharma").unwrap();
        assert_eq!(priya.key(), "priya sharma");
        assert_eq!(priya.label(), "Priya Sharma");
        assert_eq!(Recipient::from_key(priya.key()), Some(priya));
        for key in ["", "   ", "a, b", "#general", "x@y.com"] {
            assert_eq!(Recipient::from_key(key), None, "{key:?}");
        }
        assert_eq!(Recipient::from_key("__proto__").unwrap().key(), "__proto__");
    }
}
