use super::{Action, Engine};
use crate::context::field::FieldKey;
use crate::context::policy::enough_context;
use crate::{FieldSnapshot, Placement, SkipReason, check};

pub(super) enum Release {
    Edit,
    Nothing,
    EditOrMove(Option<Placement>),
    Crowded,
    Failed,
}

pub(super) struct Dismissal {
    pub(super) field: FieldKey,
    before: String,
    release: Release,
}

impl Dismissal {
    pub(super) fn of(field: &FieldSnapshot, release: Release) -> Self {
        Self {
            field: FieldKey::of(field),
            before: field.before.clone(),
            release,
        }
    }

    pub(super) fn holds(&self, field: &FieldSnapshot) -> bool {
        self.field.matches(field)
            && self.before == field.before
            && match self.release {
                Release::Edit | Release::Nothing | Release::Crowded | Release::Failed => true,
                Release::EditOrMove(placement) => placement == field.placement,
            }
    }
}

impl Engine {
    pub fn skip(&self) -> Option<SkipReason> {
        let field = self.field.as_ref()?;
        let verdict = check(field, &self.config).and_then(|()| {
            if enough_context(field, &self.config) {
                Ok(())
            } else {
                Err(SkipReason::TooShort)
            }
        });
        let paused = self.ignores.is_paused(&field.app);
        match verdict {
            Err(reason)
                if !(paused && matches!(reason, SkipReason::TooShort | SkipReason::NotProse)) =>
            {
                return Some(reason);
            }
            _ if paused => return Some(SkipReason::AutoPaused),
            _ => {}
        }
        verdict.err().or_else(|| {
            if field.placement.is_none() {
                return Some(SkipReason::NoSpot);
            }
            let answered = self.unanswered.as_ref().filter(|_| self.is_idle());
            let held = self
                .dismissed
                .as_ref()
                .or(answered)
                .filter(|dismissal| dismissal.holds(field))?;
            match held.release {
                Release::Edit => None,
                Release::Nothing => Some(SkipReason::NothingGood),
                Release::EditOrMove(_) | Release::Crowded => Some(SkipReason::NoRoom),
                Release::Failed => Some(SkipReason::Failed),
            }
        })
    }

    pub(super) fn hold_back(&mut self, field: &FieldSnapshot) {
        self.dismissed = Some(Dismissal::of(field, Release::Edit));
    }

    pub(super) fn on_dismiss(&mut self, out: &mut Vec<Action>) {
        let ignored = self.unengaged_app();
        self.decline_offer(true, out);
        self.reset(out);
        if let Some(app) = ignored {
            self.note_ignored(&app, out);
        }
        self.dismissed = self
            .field
            .as_ref()
            .map(|field| Dismissal::of(field, Release::Edit));
    }

    pub(super) fn give_up(&mut self, out: &mut Vec<Action>) {
        self.withdraw(out);
        self.forced = None;
        let Some(field) = &self.field else { return };
        let repeated = self
            .crowded_at
            .as_ref()
            .is_some_and(|(key, before)| key.matches(field) && *before == field.before);
        let release = if repeated {
            Release::Crowded
        } else {
            Release::EditOrMove(field.placement)
        };
        self.crowded_at = Some((FieldKey::of(field), field.before.clone()));
        self.dismissed = Some(Dismissal::of(field, release));
    }
}
