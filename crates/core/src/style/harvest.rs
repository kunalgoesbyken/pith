use unicode_segmentation::UnicodeSegmentation;

use super::memory::Sample;
use super::recipient::Recipient;
use super::sentence::Sentence;
use crate::context::field::FieldKey;
use crate::context::policy::check_forced;
use crate::memory::unix_now;
use crate::recent::may_keep;
use crate::text::{is_finished, open_sentence};
use crate::{Config, FieldSnapshot};

struct Pending {
    key: FieldKey,
    anchor: String,
}

#[derive(Default)]
pub(crate) struct Harvest(Option<Pending>);

fn may_learn(field: &FieldSnapshot, config: &Config, text: &str) -> bool {
    config.uses_style()
        && config.remembers(&field.app)
        && !field.mid_line()
        && check_forced(field, config).is_ok()
        && may_keep(field, text)
}

impl Harvest {
    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }

    pub(crate) fn accepted(&mut self, field: &FieldSnapshot, config: &Config, text: &str) {
        self.0 = (!text.trim().is_empty() && may_learn(field, config, text)).then(|| Pending {
            key: FieldKey::of(field),
            anchor: format!("{}{}", open_sentence(&field.before), text.trim_end()),
        });
    }

    pub(crate) fn observe(&mut self, field: &FieldSnapshot, config: &Config) -> Option<Sample> {
        let pending = self.0.as_ref()?;
        if !pending.key.matches(field) || !field.before.contains(&pending.anchor) {
            self.0 = None;
            return None;
        }
        if !is_finished(&field.before) {
            return None;
        }
        let pending = self.0.take()?;
        let last = field.before.trim_end().unicode_sentences().last()?;
        if !may_learn(field, config, last) || !last.starts_with(&pending.anchor) {
            return None;
        }
        let sample = Sample::new(Sentence::learnable(last)?, &field.app).seen(
            unix_now(),
            &field.window_key,
            &field.full_title,
        );
        Some(sample.to(Recipient::of(field, config)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(before: &str) -> FieldSnapshot {
        FieldSnapshot {
            field_id: 1,
            app: "slack".into(),
            before: before.into(),
            ..Default::default()
        }
    }

    fn config(people: bool) -> Config {
        Config {
            style_memory: true,
            people_memory: people,
            ..Config::default()
        }
    }

    fn learned(config: &Config) -> Option<Sample> {
        let mut harvest = Harvest::default();
        harvest.accepted(
            &field("Hi Priya, please send the"),
            config,
            " final version of it.",
        );
        harvest.observe(
            &field("Hi Priya, please send the final version of it. "),
            config,
        )
    }

    #[test]
    fn the_sentence_carries_the_person_it_was_written_to() {
        let sample = learned(&config(true)).unwrap();
        assert_eq!(sample.recipient, Recipient::from_key("priya"));
    }

    #[test]
    fn the_sentence_is_learned_without_a_person_when_people_are_off() {
        let sample = learned(&config(false)).unwrap();
        assert_eq!(sample.recipient, None);
    }

    #[test]
    fn nothing_is_learned_when_style_is_off() {
        let off = Config {
            style_memory: false,
            people_memory: true,
            ..Config::default()
        };
        assert_eq!(learned(&off), None);
    }
}
