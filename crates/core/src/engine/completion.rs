use std::time::Instant;

use super::dismissal::{Dismissal, Release};
use super::show::Shown;
use super::{Action, Engine, Phase};
use crate::context::expand::build_expansion;
use crate::context::policy::enough_context;
use crate::context::reply::checked_reply;
use crate::{
    Attribution, Completion, CompletionRequest, FieldSnapshot, Gate, Primer, Recalled, StopReason,
    build, build_reply, log, suggestion,
};

impl Engine {
    pub(super) fn schedule(&mut self, out: &mut Vec<Action>) {
        let Some(field) = &self.field else { return };
        let dismissed = self
            .dismissed
            .as_ref()
            .is_some_and(|dismissal| dismissal.holds(field));
        if dismissed
            || !self.autosuggestible_by_check(field)
            || !enough_context(field, &self.config)
        {
            return;
        }
        out.push(Action::ScheduleDebounce {
            generation: self.generation,
            delay_ms: self.config.debounce_ms,
        });
    }

    pub(super) fn on_debounce(&mut self, generation: u64, out: &mut Vec<Action>) {
        if generation != self.generation {
            return;
        }
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Checking(finished) => self.unspelled = Some(finished),
            other => self.phase = other,
        }
        if !self.is_idle() {
            return;
        }
        let Some(field) = &self.field else { return };
        if field.placement.is_none() || self.suppressed(field) {
            return;
        }
        let request = self.request(field);
        self.sent = Some(request.prompt.clone());
        self.phase = Phase::Requested;
        out.push(Action::StartCompletion {
            generation,
            request,
        });
    }

    fn recalled(&self, field: &FieldSnapshot) -> Recalled {
        self.recall.borrow_mut().pick(
            (&self.recent, &self.about, &self.memory),
            field,
            &self.config,
            Instant::now(),
        )
    }

    fn primer(&self, field: &FieldSnapshot) -> Primer {
        Primer::select(&self.style, field, &self.config)
    }

    pub(super) fn request(&self, field: &FieldSnapshot) -> CompletionRequest {
        let recalled = self.recalled(field);
        build(field, &self.config, &self.primer(field), &recalled)
    }

    pub(super) fn asked_request(&self, field: &FieldSnapshot) -> CompletionRequest {
        if let Some(note) = self.note_of(field) {
            return build_expansion(field, &self.config, &note.body);
        }
        if !self.is_replying(field) {
            return self.request(field);
        }
        self.recall.borrow_mut().clear();
        let recalled = self.recalled(field);
        build_reply(field, &self.config, &self.primer(field), &recalled)
    }

    pub(super) fn on_completed(
        &mut self,
        generation: u64,
        result: Result<Completion, String>,
        out: &mut Vec<Action>,
    ) {
        if generation != self.generation || !matches!(self.phase, Phase::Requested) {
            return;
        }
        self.phase = Phase::Idle;
        let Some(sent) = self.sent.take() else {
            return;
        };
        self.unanswered = None;
        let Ok(completion) = result else {
            self.unanswered = self
                .field
                .as_ref()
                .map(|field| Dismissal::of(field, Release::Failed));
            return;
        };
        let Some(field) = &self.field else { return };
        if let Some(note) = self.note_of(field).cloned() {
            return self.offer_expansion(&completion, note, out);
        }
        let reply = self.is_replying(field);
        let gate = if self.is_forced(field) {
            Gate::Asked
        } else {
            Gate::Auto {
                ignored_in_a_row: self.ignores.in_a_row(&field.app),
            }
        };
        let text = if reply {
            checked_reply(&completion, field, &self.config, &sent)
                .inspect_err(|dropped| log(&format!("reply dropped: {}", dropped.name())))
                .ok()
        } else {
            suggestion(
                &completion,
                &field.before,
                &field.after,
                &self.config,
                gate,
                &sent,
            )
        };
        let Some(text) = text else {
            if completion.stop != StopReason::Cancelled {
                let nothing = Some(Dismissal::of(field, Release::Nothing));
                if gate == Gate::Asked {
                    self.dismissed = nothing;
                } else {
                    self.unanswered = nothing;
                }
            }
            return;
        };
        if field.placement.is_none() {
            return;
        }
        let source = if reply {
            let recalled = self.recall.borrow().source_of_reply(field, &text);
            recalled.or_else(|| Some(Attribution::draft()))
        } else {
            self.recall.borrow().source_of(field, &text)
        };
        self.phase = Phase::Showing(Shown {
            text,
            cuts: Vec::new(),
            source,
            shown_at: Some(Instant::now()),
            engaged: false,
            counted: false,
            reply,
        });
        self.show_current(out);
    }
}
