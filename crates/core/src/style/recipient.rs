use crate::context::nearby::{Nearby, plain};
use crate::context::title::SEPARATORS;
use crate::{Config, FieldSnapshot};

const GREETINGS: &[&str] = &[
    "hi",
    "hey",
    "hello",
    "dear",
    "hiya",
    "hola",
    "hallo",
    "bonjour",
    "salut",
    "cher",
    "ch\u{e8}re",
    "liebe",
    "lieber",
    "servus",
    "moin",
    "estimado",
    "estimada",
    "querido",
    "querida",
    "ol\u{e1}",
    "oi",
    "ciao",
    "hej",
    "hei",
];
const GROUP_WORDS: &[&str] = &[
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
    "bro",
    "bruh",
    "man",
    "dude",
    "mate",
    "buddy",
    "fam",
    "sis",
    "boss",
    "hiring",
    "manager",
    "recruiter",
    "recruiting",
    "hr",
    "committee",
    "colleagues",
    "world",
    "ladies",
    "gentlemen",
    "sirs",
    "gents",
    "zusammen",
    "alle",
    "allemaal",
    "leute",
    "kollegen",
    "kolleginnen",
    "freunde",
    "gr\u{fc}\u{df}e",
    "gr\u{fc}sse",
    "tous",
    "toutes",
    "\u{e9}quipe",
    "amis",
    "madame",
    "monsieur",
    "mesdames",
    "messieurs",
    "todos",
    "todas",
    "equipo",
    "amigos",
    "se\u{f1}or",
    "se\u{f1}ora",
    "pessoal",
    "senhor",
    "senhora",
    "tutti",
    "amici",
    "colleghi",
    "ragazzi",
    "signore",
    "signora",
    "allerseits",
    "eltern",
    "familie",
    "freund",
    "freundin",
    "kollege",
    "kollegin",
    "kunde",
    "kunden",
    "mitarbeiter",
    "gente",
    "chicos",
    "chicas",
    "coll\u{e8}gues",
];
const TERMINATORS: [char; 3] = [',', '!', ':'];
const NAME_JOINERS: [char; 3] = ['\'', '-', '\u{2019}'];
const GROUP_MARKS: [char; 5] = [',', '+', '#', '@', '|'];
const MAX_NAME_WORDS: usize = 2;
const TO_LABEL: &str = "to";
const ADDRESS_OPEN: char = '<';
const ADDRESS_CLOSE: char = '>';
const LIST_BREAKS: [char; 2] = [';', ','];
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
    let lower = word.to_lowercase();
    word.chars().count() >= MIN_WORD_CHARS
        && word
            .chars()
            .all(|c| c.is_alphabetic() || NAME_JOINERS.contains(&c))
        && word.chars().next().is_some_and(char::is_uppercase)
        && !GROUP_WORDS.contains(&lower.as_str())
        && !GREETINGS.contains(&lower.as_str())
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
        Self::merge(Self::from_cues(field), Self::from_greeting(&field.before))
    }

    pub(crate) fn from_cues(field: &FieldSnapshot) -> Option<Self> {
        field
            .chat_with
            .clone()
            .or_else(|| Self::from_to(&field.nearby))
    }

    fn from_to(nearby: &Nearby) -> Option<Self> {
        let mut values = nearby.form_values(TO_LABEL);
        let value = values.next().filter(|_| values.next().is_none())?;
        let name = Self::lone_name(value)?;
        let words: Vec<&str> = name.split_whitespace().collect();
        let sound = !words.is_empty()
            && words.len() <= MAX_NAME_WORDS
            && words.iter().all(|word| is_name_word(word));
        sound.then(|| Self::person(&words.join(" "))).flatten()
    }

    fn lone_name(value: &str) -> Option<&str> {
        if value.contains(LIST_BREAKS) {
            return None;
        }
        let Some((name, address)) = value.split_once(ADDRESS_OPEN) else {
            return Some(value);
        };
        let inner = address.strip_suffix(ADDRESS_CLOSE)?;
        (!inner.contains([ADDRESS_OPEN, ADDRESS_CLOSE])).then_some(name)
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
    use crate::context::nearby::{CueKind, Nearby, RawCue};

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
            ("Hey Bro,", None),
            ("Hi Man,", None),
            ("Hi Dude,", None),
            ("Hey Mate,", None),
            ("Hi Buddy,", None),
            ("Hi Guys,", None),
            ("Hi guys,", None),
            ("Dear Hiring Manager,", None),
            ("Dear Sir or Madam,", None),
            ("Hello World,", None),
            (
                "Hello World
print",
                None,
            ),
            ("Dear Recruiter,", None),
            ("Hi Priya Sharma,", some("priya sharma")),
            ("Hello Marco!", some("marco")),
            ("Bonjour Marie,", some("marie")),
            ("Lieber Max!", some("max")),
            ("Ciao Marco!", some("marco")),
            ("Hola Ana,", some("ana")),
            ("Hej Anna,", some("anna")),
            ("Olá Joana,", some("joana")),
            ("Hallo Zusammen,", None),
            ("Hola Todos,", None),
            ("Bonjour Tous,", None),
            ("Liebe Leute,", None),
            ("Liebe Grüße!", None),
            ("Bonjour Madame,", None),
            ("Ciao Tutti!", None),
            ("Cara Smith, please call", None),
            ("Moin Moin,", None),
            ("Hi Dear,", None),
            ("Liebe Eltern,", None),
            ("Bonjour marie,", None),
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

    fn mailed(to: &str, before: &str) -> Option<String> {
        let nearby = Nearby::shape(
            vec![RawCue::new(CueKind::FormValue, Some("To"), to)],
            "",
            before,
        );
        let field = FieldSnapshot {
            app: "outlook".into(),
            before: before.into(),
            nearby,
            ..Default::default()
        };
        Recipient::of(&field, &config(true)).map(|r| r.key().to_string())
    }

    #[test]
    fn the_to_field_names_the_person_before_and_with_the_greeting() {
        for (to, before, expected) in [
            ("Sarah Chen", "", some("sarah chen")),
            ("Sarah Chen", "Hi Sarah,", some("sarah chen")),
            ("Sarah Chen", "Hi Sarah Chen,", some("sarah chen")),
            ("Sarah Chen", "Hi Rahul,", None),
            ("Sarah", "ok sounds good", some("sarah")),
            ("Sarah Chen <sarah@example.com>", "", some("sarah chen")),
            (
                "Sarah Chen <sarah@x.com>; Rahul Rao <rahul@x.com>",
                "",
                None,
            ),
            (
                "Sarah Chen <sarah@x.com>, Rahul Rao <rahul@x.com>",
                "",
                None,
            ),
            ("Sarah Chen <sarah@x.com>; Rahul", "", None),
            ("Sarah Chen <sarah@x.com> Rahul", "", None),
            ("Sarah Chen <sarah@x.com", "", None),
            ("Sarah Chen <<sarah@x.com>>", "", None),
            ("Sarah Chen <sarah@x.com>", "Hi Sarah,", some("sarah chen")),
            ("sarah@example.com", "", None),
            ("Sarah Chen; Rahul Rao", "", None),
            ("Sarah Chen, Rahul Rao", "", None),
            ("Marketing Team", "", None),
            ("Hiring Manager", "", None),
            ("Sarah Chen Rao Jr", "", None),
            ("", "", None),
        ] {
            assert_eq!(mailed(to, before), expected, "{to:?} {before:?}");
        }
    }

    #[test]
    fn only_the_to_label_counts_and_a_chat_title_comes_first() {
        let cue = |label: &str, value: &str| {
            Nearby::shape(
                vec![RawCue::new(CueKind::FormValue, Some(label), value)],
                "",
                "",
            )
        };
        let found = |nearby: Nearby, chat_with: Option<Recipient>| {
            let field = FieldSnapshot {
                nearby,
                chat_with,
                ..Default::default()
            };
            Recipient::of(&field, &config(true)).map(|r| r.key().to_string())
        };
        assert_eq!(found(cue("to", "Sarah"), None), some("sarah"));
        assert_eq!(found(cue("TO:", "Sarah"), None), some("sarah"));
        assert_eq!(found(cue("Cc", "Sarah"), None), None);
        assert_eq!(found(cue("Subject", "Sarah"), None), None);
        assert_eq!(found(cue("Tomorrow", "Sarah"), None), None);
        assert_eq!(
            found(cue("To", "Sarah"), Recipient::from_key("priya")),
            some("priya")
        );
        assert_eq!(
            found(cue("To", "Priya"), Recipient::from_key("priya")),
            some("priya")
        );
        let off = FieldSnapshot {
            nearby: cue("To", "Sarah"),
            ..Default::default()
        };
        assert_eq!(Recipient::of(&off, &config(false)), None);
        let private = FieldSnapshot {
            private_window: true,
            ..off
        };
        assert_eq!(Recipient::of(&private, &config(true)), None);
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
