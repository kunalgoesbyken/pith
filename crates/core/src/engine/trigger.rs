use super::{Action, Engine, Phase};
use crate::context::field::FieldKey;
use crate::context::policy::{check_forced, enough_context};
use crate::{FieldSnapshot, SkipReason, check};

impl Engine {
    pub(super) fn is_forced(&self, field: &FieldSnapshot) -> bool {
        self.forced.as_ref().is_some_and(|key| key.matches(field))
    }

    pub(super) fn eligible(&self, field: &FieldSnapshot) -> Result<(), SkipReason> {
        if self.is_forced(field) {
            self.check_asked(field)
        } else {
            check(field, &self.config)
        }
    }

    pub(super) fn replies_to(&self, field: &FieldSnapshot) -> bool {
        self.config.uses_nearby()
            && field.nearby.has_message()
            && !enough_context(field, &self.config)
    }

    fn check_asked(&self, field: &FieldSnapshot) -> Result<(), SkipReason> {
        match check_forced(field, &self.config) {
            Err(SkipReason::TooShort) if self.replies_to(field) => Ok(()),
            verdict => verdict,
        }
    }

    pub(super) fn suppressed(&self, field: &FieldSnapshot) -> bool {
        self.eligible(field).is_err()
            || (!self.is_forced(field) && self.ignores.is_paused(&field.app))
    }

    pub(super) fn on_trigger(&mut self, out: &mut Vec<Action>) {
        let Some(field) = &self.field else { return };
        if !matches!(self.phase, Phase::Idle | Phase::Checking(_))
            || self.replacing.is_some()
            || field.placement.is_none()
            || self.check_asked(field).is_err()
        {
            return;
        }
        let forced = FieldKey::of(field);
        self.dismissed = None;
        self.reset(out);
        self.forced = Some(forced);
        self.phase = Phase::Requested;
        if let Some(field) = &self.field {
            out.push(Action::StartCompletion {
                generation: self.generation,
                request: self.asked_request(field),
            });
        }
    }
}
