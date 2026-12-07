use std::time::Instant;

use super::correction::Offer;
use super::{Action, Engine, Phase};
use crate::context::field::FieldKey;
use crate::facts::Typed;
use crate::{Attribution, Correction, FieldSnapshot, TriggerMode, check};

const BOUNDARIES: [char; 5] = [' ', '.', ',', ';', '!'];
const NUMBER_JOINERS: [char; 2] = ['.', ','];

impl Engine {
    pub(super) fn fact_cue(&self, field: &FieldSnapshot) -> Option<Correction> {
        let wanted = self.config.uses_fact_check()
            && self.replacing.is_none()
            && self.config.trigger_mode == TriggerMode::Auto
            && field.placement.is_some()
            && !field.private_window
            && check(field, &self.config).is_ok()
            && !self.ignores.is_paused(&field.app);
        if !wanted {
            return None;
        }
        let previous = self
            .field
            .as_ref()
            .filter(|previous| FieldKey::of(previous).matches(field))?;
        if previous.before.ends_with(char::is_whitespace) {
            return None;
        }
        let boundary = field.before.strip_prefix(previous.before.as_str())?;
        let mut letters = boundary.chars();
        if !letters.next().is_some_and(|c| BOUNDARIES.contains(&c)) || letters.next().is_some() {
            return None;
        }
        let typed = Typed::of(&previous.before)?;
        let recalled = self.recall.borrow().peek(
            (&self.recent, &self.about, &self.memory),
            field,
            &self.config,
            Instant::now(),
        );
        let evidence: Vec<(&str, Attribution)> = if typed.is_dated() {
            recalled.recent_evidence().collect()
        } else {
            recalled.evidence().collect()
        };
        let lines: Vec<&str> = evidence.iter().map(|(line, _)| *line).collect();
        let fix = typed.contradiction(&lines, boundary)?;
        let correction = Correction {
            word: fix.word,
            replacement: fix.replacement,
            boundary: boundary.to_string(),
            cue: evidence
                .into_iter()
                .nth(fix.source)
                .map(|(_, source)| source),
        };
        (!self.declined.contains(&correction.decline_key())).then_some(correction)
    }

    pub(super) fn continues_number(&self, field: &FieldSnapshot) -> bool {
        let (Phase::Offering(offer), Some(previous)) = (&self.phase, &self.field) else {
            return false;
        };
        offer.correction.cue.is_some()
            && offer
                .correction
                .boundary
                .chars()
                .all(|c| NUMBER_JOINERS.contains(&c))
            && field
                .before
                .strip_prefix(previous.before.as_str())
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    }

    pub(super) fn offer_cue(&mut self, correction: Correction, out: &mut Vec<Action>) {
        self.phase = Phase::Offering(Offer {
            correction,
            shown_at: Instant::now(),
        });
        self.show_current(out);
    }
}
