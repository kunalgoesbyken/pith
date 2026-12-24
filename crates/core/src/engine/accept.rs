use std::time::{Duration, Instant};

use crate::context::field::FieldKey;

use super::show::Shown;
use super::{Action, Engine, Phase};
use crate::text::ends_spaced_word;
use crate::{FieldSnapshot, TabAccepts, next_phrase, next_word};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Span {
    Word,
    Phrase,
    All,
}

impl Span {
    pub(super) fn of_tab(tab: TabAccepts) -> Self {
        match tab {
            TabAccepts::Phrase => Self::Phrase,
            TabAccepts::All => Self::All,
        }
    }

    fn take(self, suggestion: &str) -> &str {
        match self {
            Self::Word => next_word(suggestion),
            Self::Phrase => next_phrase(suggestion),
            Self::All => suggestion,
        }
    }
}

pub(super) const LANDING_GRACE: Duration = Duration::from_millis(1500);

pub(super) struct Landing {
    pub(super) text: String,
    pub(super) by_word: bool,
    pub(super) at: Instant,
}

fn closes_spaced_word(field: &FieldSnapshot, accepted: &str) -> bool {
    field.after.text().is_empty() && ends_spaced_word(&format!("{}{accepted}", field.before))
}

impl Engine {
    pub fn can_accept(&self, now: Instant, moves_caret: bool) -> bool {
        let shown_at = match &self.phase {
            Phase::Showing(shown) => shown.shown_at,
            Phase::Offering(offer) => Some(offer.shown_at),
            Phase::Idle | Phase::Requested | Phase::Checking(_) => return false,
        };
        let Some(field) = &self.field else {
            return false;
        };
        let racing = shown_at.is_some_and(|at| {
            now.saturating_duration_since(at) < Duration::from_millis(self.config.accept_race_ms)
        });
        !racing && (!moves_caret || field.after.ends_text())
    }

    pub(super) fn on_accept(&mut self, span: Span, out: &mut Vec<Action>) {
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Offering(offer) => self.accept_correction(offer.correction, out),
            Phase::Showing(shown) => self.accept_suggestion(shown, span, out),
            other => self.phase = other,
        }
    }

    pub(super) fn note_insert(&mut self) {
        self.writer.accepted();
        self.notice.accepted();
    }

    pub(super) fn on_insert_failed(&mut self, out: &mut Vec<Action>) {
        if let Some((field_id, text)) = self.overwriting.take() {
            out.push(Action::Collapse { field_id, text });
        }
        if let Some(field) = &mut self.field {
            for landing in self.unlanded.iter().rev() {
                let Some(kept) = field.before.strip_suffix(landing.text.as_str()) else {
                    break;
                };
                field.before.truncate(kept.len());
            }
        }
        for landing in &self.unlanded {
            self.counts.forget_accept(&landing.text, landing.by_word);
        }
        self.last_accept = None;
        if let Some(field) = self.field.as_ref().map(|field| field.app.clone()) {
            self.tell_ignored(&field, out);
        }
        self.reset(out);
    }

    fn accept_suggestion(&mut self, shown: Shown, span: Span, out: &mut Vec<Action>) {
        self.overwriting = None;
        if !shown.engaged {
            self.counts.record_used();
        }
        let suggestion = shown.text;
        let span = match span {
            Span::Phrase if shown.reply => Span::All,
            other => other,
        };
        let mut accepted = span.take(&suggestion).to_string();
        let mut rest = suggestion[accepted.len()..].to_string();
        let mid_line = self.field.as_ref().is_some_and(FieldSnapshot::mid_line);
        if mid_line && rest.trim().is_empty() {
            accepted.push_str(&rest);
            rest.clear();
        }
        if let Some(field) = &self.field {
            self.ignores.accepted(&field.app);
            if self.config.smart_space && rest.is_empty() && closes_spaced_word(field, &accepted) {
                accepted.push(' ');
            }
            self.harvest.accepted(field, &self.config, &accepted);
        }
        self.counts.record_accept(&accepted, span == Span::Word);
        out.push(Action::Insert(accepted.clone()));
        self.note_insert();
        if let Some(field) = &mut self.field {
            field.before.push_str(&accepted);
        }
        self.last_accept = self
            .field
            .as_ref()
            .map(|field| (FieldKey::of(field), accepted.clone()));
        self.unlanded.push(Landing {
            text: accepted,
            by_word: span == Span::Word,
            at: Instant::now(),
        });
        if rest.trim().is_empty() {
            self.forced = None;
            self.withdraw(out);
            self.generation += 1;
            if !mid_line {
                self.schedule(out);
            }
        } else {
            self.phase = Phase::Showing(Shown {
                text: rest,
                cuts: Vec::new(),
                source: shown.source,
                shown_at: None,
                engaged: true,
                counted: true,
                reply: shown.reply,
            });
            self.show_current(out);
        }
    }
}
