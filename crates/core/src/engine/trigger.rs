use super::{Action, Engine, Phase};
use crate::context::field::FieldKey;
use crate::context::policy::{check_forced, enough_context};
use crate::text::shorthand::{RoughNote, rough_note};
use crate::{FieldSnapshot, SkipReason, TriggerMode, check};

pub(super) struct Asked {
    key: FieldKey,
    reply: bool,
    note: Option<RoughNote>,
}

impl Engine {
    fn asked_of(&self, field: &FieldSnapshot) -> Option<&Asked> {
        self.forced
            .as_ref()
            .filter(|asked| asked.key.matches(field))
    }

    pub(super) fn is_forced(&self, field: &FieldSnapshot) -> bool {
        self.asked_of(field).is_some()
    }

    pub(super) fn is_replying(&self, field: &FieldSnapshot) -> bool {
        self.asked_of(field).is_some_and(|asked| asked.reply)
    }

    pub(super) fn note_of(&self, field: &FieldSnapshot) -> Option<&RoughNote> {
        self.asked_of(field)?.note.as_ref()
    }

    fn rough_note_of(&self, field: &FieldSnapshot) -> Option<RoughNote> {
        (self.config.expand_notes && !field.mid_line())
            .then(|| rough_note(&field.before))
            .flatten()
    }

    pub(super) fn eligible(&self, field: &FieldSnapshot) -> Result<(), SkipReason> {
        match self.asked_of(field) {
            Some(asked) => self.check_asked(field, asked.reply),
            None => check(field, &self.config),
        }
    }

    fn replies_to(&self, field: &FieldSnapshot) -> bool {
        self.config.can_reply()
            && !field.mid_line()
            && field.nearby.has_message()
            && !enough_context(field, &self.config)
    }

    fn check_asked(&self, field: &FieldSnapshot, reply: bool) -> Result<(), SkipReason> {
        match check_forced(field, &self.config) {
            Err(SkipReason::TooShort) if reply => Ok(()),
            verdict => verdict,
        }
    }

    pub(super) fn autosuggestible(&self, field: &FieldSnapshot) -> bool {
        self.config.trigger_mode == TriggerMode::Auto
            && self.replacing.is_none()
            && field.placement.is_some()
            && !self.ignores.is_paused(&field.app)
    }

    pub(super) fn autosuggestible_by_check(&self, field: &FieldSnapshot) -> bool {
        self.autosuggestible(field) && check(field, &self.config).is_ok()
    }

    pub(super) fn suppressed(&self, field: &FieldSnapshot) -> bool {
        self.eligible(field).is_err()
            || (!self.is_forced(field) && self.ignores.is_paused(&field.app))
    }

    pub(super) fn complete_plainly(&mut self, out: &mut Vec<Action>) {
        if let Some(asked) = &mut self.forced {
            asked.note = None;
        }
        let Some(field) = &self.field else { return };
        self.generation += 1;
        let request = self.asked_request(field);
        self.sent = Some(request.prompt.clone());
        self.phase = Phase::Requested;
        out.push(Action::StartCompletion {
            generation: self.generation,
            request,
        });
    }

    pub(super) fn on_trigger(&mut self, out: &mut Vec<Action>) {
        let Some(field) = &self.field else { return };
        let note = self.rough_note_of(field);
        let reply = note.is_none() && self.replies_to(field);
        if !matches!(self.phase, Phase::Idle | Phase::Checking(_))
            || self.replacing.is_some()
            || field.placement.is_none()
            || self.check_asked(field, reply).is_err()
        {
            return;
        }
        let asked = Asked {
            key: FieldKey::of(field),
            reply,
            note,
        };
        self.dismissed = None;
        self.reset(out);
        self.forced = Some(asked);
        self.phase = Phase::Requested;
        if let Some(field) = &self.field {
            let request = self.asked_request(field);
            self.sent = Some(request.prompt.clone());
            out.push(Action::StartCompletion {
                generation: self.generation,
                request,
            });
        }
    }
}
