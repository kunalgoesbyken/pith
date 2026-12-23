use std::time::Instant;

use super::replacing::{Replacing, SelectOutcome};
use super::{Action, Engine, Phase};
use crate::context::expand::expansion;
use crate::context::field::FieldKey;
use crate::recent::may_keep;
use crate::text::shorthand::RoughNote;
use crate::text::typo::Finished;
use crate::{Completion, Correction, FieldSnapshot, Spelling, StopReason};

const MAX_SPELL_WAIT_MS: u64 = 1_000;
const MAX_REPLACE_WAIT_MS: u64 = 3_000;

pub(super) struct Offer {
    pub(super) correction: Correction,
    pub(super) shown_at: Instant,
    pub(super) from_completion: bool,
    pub(super) spelled: bool,
}

impl Engine {
    pub(super) fn finished_word(&self, field: &FieldSnapshot) -> Option<Finished> {
        let previous = self
            .field
            .as_ref()
            .filter(|previous| FieldKey::of(previous).matches(field))?;
        Finished::of(&previous.before, &field.before)
    }

    pub(super) fn decline_offer(&mut self, lasting: bool, out: &mut Vec<Action>) {
        if let Phase::Offering(offer) = &self.phase
            && !offer.from_completion
        {
            let app = self.field.as_ref().map_or("", |field| field.app.as_str());
            self.declined
                .insert(&offer.correction.decline_key(), app, lasting);
            let word = &offer.correction.word;
            if lasting
                && offer.spelled
                && self
                    .field
                    .as_ref()
                    .is_some_and(|field| may_keep(field, word))
            {
                out.push(Action::SkipWord(word.clone()));
            }
        }
    }

    fn offerable(&self) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.placement.is_some() && self.eligible(field).is_ok())
    }

    fn present(&mut self, correction: Correction, spelled: bool, out: &mut Vec<Action>) {
        self.phase = Phase::Offering(Offer {
            correction,
            shown_at: Instant::now(),
            from_completion: false,
            spelled,
        });
        self.show_current(out);
    }

    fn retire_completion(&mut self, out: &mut Vec<Action>) {
        match self.phase {
            Phase::Requested => {
                self.phase = Phase::Idle;
                out.push(Action::CancelCompletion);
            }
            Phase::Showing(_) => self.withdraw(out),
            Phase::Idle | Phase::Checking(_) | Phase::Offering(_) => {}
        }
    }

    pub(super) fn start_check(
        &mut self,
        finished: Option<Finished>,
        out: &mut Vec<Action>,
    ) -> bool {
        let (Some(finished), Some(field)) = (finished, &self.field) else {
            return false;
        };
        let Some(language) = field.language.clone() else {
            return false;
        };
        let wanted = self.config.typo_fix
            && !field.mid_line()
            && self.autosuggestible_by_check(field)
            && !self.config.skips_typo(finished.word())
            && !self.declined.contains(finished.word());
        if !wanted {
            return false;
        }
        out.push(Action::CheckSpelling {
            generation: self.generation,
            language,
            word: finished.word().to_string(),
        });
        out.push(Action::ScheduleDebounce {
            generation: self.generation,
            delay_ms: MAX_SPELL_WAIT_MS,
        });
        self.phase = Phase::Checking(finished);
        true
    }

    pub(super) fn on_spelled(
        &mut self,
        generation: u64,
        spelling: Spelling,
        out: &mut Vec<Action>,
    ) {
        if generation != self.generation {
            return;
        }
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Checking(finished) => self.offer(finished, spelling, out),
            other => {
                self.phase = other;
                self.offer_late(spelling, out);
            }
        }
    }

    fn offer(&mut self, finished: Finished, spelling: Spelling, out: &mut Vec<Action>) {
        match finished.correct(spelling).filter(|_| self.offerable()) {
            Some(correction) => self.present(correction, true, out),
            None => self.schedule(out),
        }
    }

    fn offer_late(&mut self, spelling: Spelling, out: &mut Vec<Action>) {
        let untouched = match &self.phase {
            Phase::Idle | Phase::Requested => true,
            Phase::Showing(shown) => !shown.engaged,
            Phase::Checking(_) | Phase::Offering(_) => false,
        };
        let Some(finished) = self.unspelled.take().filter(|_| untouched) else {
            return;
        };
        let standing = self
            .field
            .as_ref()
            .is_some_and(|field| finished.ends(&field.before));
        let Some(correction) = finished
            .correct(spelling)
            .filter(|_| standing && self.offerable())
        else {
            return;
        };
        self.retire_completion(out);
        self.present(correction, true, out);
    }

    pub(super) fn offer_expansion(
        &mut self,
        completion: &Completion,
        note: RoughNote,
        out: &mut Vec<Action>,
    ) {
        if !self.offerable() || completion.stop == StopReason::Cancelled {
            return;
        }
        let Some(replacement) = expansion(completion, &note.body) else {
            return self.complete_plainly(out);
        };
        self.present(
            Correction {
                word: note.body,
                replacement,
                boundary: note.boundary,
                cue: None,
            },
            false,
            out,
        );
    }

    pub(super) fn accept_correction(&mut self, correction: Correction, out: &mut Vec<Action>) {
        if let Some(field) = &self.field {
            self.replaced += 1;
            let id = self.replaced;
            out.push(Action::Replace {
                id,
                field_id: field.field_id,
                correction: correction.clone(),
            });
            out.push(Action::ArmReplaceTimeout {
                id,
                delay_ms: MAX_REPLACE_WAIT_MS,
            });
            self.replacing = Some(Replacing::of(id, correction, field));
        }
        self.note_insert();
        self.forced = None;
        self.withdraw(out);
        self.generation += 1;
    }

    pub(super) fn on_replace_timeout(&mut self, id: u64, out: &mut Vec<Action>) {
        if self
            .replacing
            .take_if(|replacing| replacing.id == id)
            .is_some()
        {
            self.schedule(out);
        }
    }

    pub(super) fn on_selected(&mut self, id: u64, outcome: SelectOutcome, out: &mut Vec<Action>) {
        let replacing = self.replacing.take_if(|replacing| replacing.id == id);
        match outcome {
            SelectOutcome::Selected { field_id, text } => {
                match replacing.filter(|replacing| !replacing.aborted) {
                    Some(replacing) => {
                        self.overwriting = Some((field_id, text));
                        out.push(Action::Overwrite(replacing.correction.corrected()))
                    }
                    None => {
                        out.push(Action::Collapse { field_id, text });
                        self.schedule(out);
                    }
                }
            }
            SelectOutcome::Unsupported => {
                if let Some(replacing) = replacing.filter(|replacing| !replacing.aborted) {
                    let app = self.field.as_ref().map_or("", |field| field.app.as_str());
                    self.declined
                        .insert(&replacing.correction.decline_key(), app, false);
                }
                self.schedule(out);
            }
            SelectOutcome::Lost => self.schedule(out),
        }
    }
}
