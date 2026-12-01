use super::memory::{Sample, StyleMemory};
use super::recipient::Recipient;
use super::sentence::script_of;
use crate::context::budget::fit_lines;
use crate::{Config, FieldSnapshot, tail_chars};

pub const EXAMPLES: usize = 3;
pub const MIN_GREETED_SAMPLES: usize = 5;
pub const STYLE_TOKENS: usize = 96;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Primer(Vec<String>);

impl Primer {
    pub fn select(memory: &StyleMemory, field: &FieldSnapshot, config: &Config) -> Self {
        if !config.uses_style() {
            return Self::default();
        }
        let context = tail_chars(&field.before, config.context_chars);
        let Some(script) = script_of(context) else {
            return Self::default();
        };
        let usable = |samples: &[Sample]| -> Vec<String> {
            let mut recent: Vec<String> = samples
                .iter()
                .rev()
                .filter(|sample| config.apps.same_app(&sample.app, &field.app))
                .filter(|sample| script_of(sample.sentence.as_str()) == Some(script))
                .filter(|sample| !context.contains(sample.sentence.as_str()))
                .take(EXAMPLES)
                .map(|sample| sample.sentence.as_str().to_string())
                .collect();
            recent.reverse();
            recent
        };
        let needed = if Recipient::from_cues(field).is_some() {
            EXAMPLES
        } else {
            MIN_GREETED_SAMPLES
        };
        let personal = Recipient::of(field, config)
            .and_then(|recipient| memory.person(&recipient))
            .filter(|person| person.samples().len() >= needed)
            .map(|person| usable(person.samples()))
            .filter(|lines| lines.len() == EXAMPLES);
        Self(personal.unwrap_or_else(|| usable(memory.entries())))
    }

    pub fn fit(&self, tokens: usize) -> Vec<&str> {
        fit_lines(self.0.iter().rev().map(String::as_str), tokens)
    }

    pub fn lines(&self) -> &[String] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppCatalog;
    use crate::context::budget::estimate_tokens;
    use crate::context::nearby::{CueKind, Nearby, RawCue};

    const FRIEND: [&str; 3] = [
        "lol no way, that is actually hilarious.",
        "omg i totally forgot we had plans tonight.",
        "ok cool, see you at the usual spot at seven.",
    ];
    const EARLIER: [&str; 2] = [
        "haha classic, i told you that would happen.",
        "sure thing, send it over whenever you are ready.",
    ];
    const MANAGER: [&str; 3] = [
        "Thank you for your prompt response and the information.",
        "Please find attached the revised proposal for your review.",
        "I would be grateful if you could confirm receipt of this.",
    ];

    fn memory(friend: &[&str], manager: &[&str]) -> StyleMemory {
        let mut memory = StyleMemory::default();
        let learn = |memory: &mut StyleMemory, text: &str, person: &str| {
            let sample = Sample::new(crate::Sentence::learnable(text).unwrap(), "slack")
                .to(Recipient::from_key(person));
            memory.learn(sample, &AppCatalog::EMPTY);
        };
        for text in friend {
            learn(&mut memory, text, "priya");
        }
        for text in manager {
            learn(&mut memory, text, "alicia");
        }
        memory
    }

    fn config(people: bool) -> Config {
        Config {
            style_memory: true,
            people_memory: people,
            ..Config::default()
        }
    }

    fn field(before: &str, title: &str) -> FieldSnapshot {
        FieldSnapshot {
            app: "slack".into(),
            before: before.into(),
            chat_with: Recipient::from_title(title),
            ..Default::default()
        }
    }

    fn lines(memory: &StyleMemory, field: &FieldSnapshot, config: &Config) -> Vec<String> {
        Primer::select(memory, field, config).lines().to_vec()
    }

    #[test]
    fn each_person_gets_their_own_examples() {
        let all = memory(&FRIEND, &MANAGER);
        let on = config(true);
        assert_eq!(
            lines(&all, &field("ok", "Priya (DM) - Acme - Slack"), &on),
            FRIEND
        );
        assert_eq!(
            lines(
                &all,
                &field("Hello Alicia, ", "Alicia (DM) - Acme - Slack"),
                &on
            ),
            MANAGER
        );
    }

    #[test]
    fn a_person_found_only_by_the_greeting_needs_more_samples_than_one_named_by_the_chat_or_the_to_field()
     {
        let on = config(true);
        let three = memory(&FRIEND, &MANAGER);
        let global = lines(&three, &field("Hi Rahul, ", ""), &on);
        assert_eq!(lines(&three, &field("Hi Priya, ", ""), &on), global);
        let to = FieldSnapshot {
            nearby: Nearby::shape(
                vec![RawCue::new(CueKind::FormValue, Some("To"), "Priya")],
                "",
                "",
            ),
            ..field("Hi Priya, ", "")
        };
        assert_eq!(lines(&three, &to, &on), FRIEND);
        let many: Vec<&str> = EARLIER.iter().chain(&FRIEND).copied().collect();
        assert_eq!(many.len(), MIN_GREETED_SAMPLES);
        let five = memory(&many, &MANAGER);
        assert_eq!(lines(&five, &field("Hi Priya, ", ""), &on), FRIEND);
        let four = memory(&many[1..], &MANAGER);
        assert_eq!(
            lines(&four, &field("Hi Priya, ", ""), &on),
            lines(&four, &field("Hi Rahul, ", ""), &on)
        );
        assert_eq!(lines(&four, &to, &on), FRIEND);
    }

    #[test]
    fn everyone_else_and_the_off_switch_get_the_global_examples() {
        let all = memory(&FRIEND, &MANAGER);
        let global = lines(&all, &field("Hi Rahul, ", ""), &config(true));
        assert_eq!(global, MANAGER);
        assert_eq!(
            global,
            lines(&all, &field("Hi Rahul, ", ""), &config(false))
        );
        assert_eq!(
            lines(&all, &field("Hi Priya, ", ""), &config(false)),
            global
        );
    }

    #[test]
    fn fewer_than_three_person_samples_fall_back_to_the_global_ones() {
        let all = memory(&FRIEND[..2], &MANAGER);
        let on = config(true);
        assert_eq!(
            lines(&all, &field("Hi Priya, ", "Priya (DM) - Acme - Slack"), &on),
            lines(&all, &field("Hi Rahul, ", ""), &on)
        );
    }

    #[test]
    fn person_samples_from_another_app_or_script_or_already_typed_do_not_count() {
        let all = memory(&FRIEND, &MANAGER);
        let on = config(true);
        let other_app = FieldSnapshot {
            app: "word".into(),
            ..field("Hi Priya, ", "")
        };
        let typed = field(&format!("Hi Priya, {} ", FRIEND[0]), "");
        let cyrillic = field("Hi Priya, привет как дела вообще ", "");
        let global = lines(&all, &field("Hi Rahul, ", ""), &on);
        assert_eq!(lines(&all, &other_app, &on), Vec::<String>::new());
        assert_eq!(lines(&all, &typed, &on), global);
        assert_eq!(lines(&all, &cyrillic, &on), Vec::<String>::new());
    }

    #[test]
    fn personal_examples_fit_the_same_budget_as_global_ones() {
        let all = memory(&FRIEND, &MANAGER);
        let primer = Primer::select(&all, &field("Hi Priya, ", ""), &config(true));
        let used: usize = primer
            .fit(STYLE_TOKENS)
            .iter()
            .map(|l| estimate_tokens(l) + 1)
            .sum();
        assert!(used <= STYLE_TOKENS);
        assert_eq!(primer.fit(0), Vec::<&str>::new());
    }
}
