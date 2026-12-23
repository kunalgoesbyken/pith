use std::time::Instant;

use unicode_segmentation::UnicodeSegmentation;

use super::accept::LANDING_GRACE;
use super::correction::Offer;
use super::{Action, Engine, Phase};
use crate::context::field::FieldKey;
use crate::text::continue_window;
use crate::{Correction, FieldSnapshot, SignOff, SkipReason, check, next_word, split_partial};

fn is_grapheme_boundary(text: &str, index: usize) -> bool {
    index == text.len() || text.grapheme_indices(true).any(|(start, _)| start == index)
}

impl Engine {
    pub(super) fn on_field_lost(&mut self, out: &mut Vec<Action>) {
        self.harvest.clear();
        let offer = self.notice.lost();
        self.offer_sign_off(offer, out);
        if let Some(replacing) = &mut self.replacing {
            replacing.aborted = true;
        }
        self.reset(out);
        self.field = None;
    }

    pub(super) fn on_field(&mut self, mut field: FieldSnapshot, out: &mut Vec<Action>) {
        self.declined.leave(field.app.as_str());
        if let Some(replacing) = &mut self.replacing {
            replacing.observe(&field);
        }
        self.replacing
            .take_if(|replacing| !replacing.field.matches(&field));
        if !field.has_selection {
            self.overwriting = None;
        }
        let landing = !self.unlanded.is_empty();
        field.typed_here = self
            .same_spot(&field)
            .is_some_and(|previous| previous.typed_here);
        if self.insert_pending(&field, out) {
            return;
        }
        let focused = self
            .field
            .as_ref()
            .is_none_or(|previous| !FieldKey::of(previous).matches(&field));
        if focused && self.warmable(&field) {
            out.push(Action::Warm(self.request(&field)));
        }
        if let Some(previous) = &self.field
            && FieldKey::of(previous).matches(&field)
        {
            field.before = continue_window(
                &previous.before,
                &field.before,
                self.config.lookback_chars(),
            );
        }
        field.typed_here = self.same_spot(&field).is_some_and(|previous| {
            if field.before == previous.before {
                previous.typed_here
            } else {
                !previous.before.starts_with(field.before.as_str())
            }
        });
        if let Some(sample) = self.harvest.observe(&field, &self.config) {
            out.push(Action::Learn(sample));
        }
        let notes = self.writer.observe(&field, &self.config);
        if !notes.is_empty() {
            out.push(Action::Remember(notes));
        }
        let offer = self.notice.observe(&field, &self.config);
        self.offer_sign_off(offer, out);
        let finished = self.finished_word(&field);
        let cue = self.fact_cue(&field);
        let suggestable = field.placement.is_some() && check(&field, &self.config).is_ok();
        let released = self
            .dismissed
            .take_if(|dismissal| {
                suggestable && dismissal.field.matches(&field) && !dismissal.holds(&field)
            })
            .is_some();
        let mut ignored = None;
        let mut undone = false;
        if let Some(previous) = &self.field {
            let same_field =
                FieldKey::of(previous).matches(&field) && self.eligible(&field).is_ok();
            undone = same_field && self.undoes_the_accept(previous, &field);
            if previous.before != field.before {
                self.last_accept = None;
            }
            if same_field && previous.before == field.before && previous.after == field.after {
                let moved = previous.placement != field.placement;
                let unblocked = released
                    || self.eligible(previous).is_err()
                    || (previous.placement.is_none() && self.is_idle());
                self.field = Some(field);
                if unblocked {
                    self.schedule(out);
                } else if moved || landing {
                    self.show_current(out);
                }
                return;
            }
            if same_field && let Some(rest) = self.typed_through(previous, &field) {
                if rest.trim().is_empty() {
                    self.ignores.accepted(&field.app);
                    self.forced = None;
                    self.withdraw(out);
                    self.field = Some(field);
                    self.schedule(out);
                } else {
                    self.field = Some(field);
                    if let Phase::Showing(shown) = &mut self.phase {
                        shown.text = rest;
                    }
                    self.show_current(out);
                }
                return;
            }
            if same_field && let Some(offer) = self.word_before_space(previous, &field) {
                self.field = Some(field);
                self.phase = Phase::Offering(offer);
                self.show_current(out);
                return;
            }
            if same_field && Self::typed_past_ghost(previous, &field) && self.was_readable() {
                ignored = self.unengaged_app();
            }
        }
        if self.typed_past(&field) && !self.continues_number(&field) {
            self.decline_offer(false, out);
        }
        self.reset(out);
        if let Some(app) = ignored {
            self.note_ignored(&app, out);
        }
        if undone {
            self.hold_back(&field);
            self.field = Some(field);
            return;
        }
        self.field = Some(field);
        if let Some(correction) = cue {
            self.offer_cue(correction, out);
        } else if !self.start_check(finished, out) {
            self.schedule(out);
        }
    }

    fn same_spot(&self, field: &FieldSnapshot) -> Option<&FieldSnapshot> {
        self.field.as_ref().filter(|previous| {
            FieldKey::of(previous).matches(field) && previous.after == field.after
        })
    }

    fn offer_sign_off(&self, offer: Option<SignOff>, out: &mut Vec<Action>) {
        if let Some(sign_off) = offer.filter(|sign_off| !self.about.has_sign_off(sign_off)) {
            out.push(Action::Noticed(sign_off));
        }
    }

    fn warmable(&self, field: &FieldSnapshot) -> bool {
        self.autosuggestible(field)
            && matches!(self.eligible(field), Ok(()) | Err(SkipReason::TooShort))
    }

    fn undoes_the_accept(&self, previous: &FieldSnapshot, field: &FieldSnapshot) -> bool {
        self.last_accept.as_ref().is_some_and(|(key, text)| {
            key.matches(field)
                && previous.after == field.after
                && previous
                    .before
                    .strip_suffix(text.as_str())
                    .is_some_and(|rest| rest.ends_with(field.before.as_str()))
        })
    }

    fn insert_pending(&mut self, field: &FieldSnapshot, out: &mut Vec<Action>) -> bool {
        if self.unlanded.is_empty() {
            return false;
        }
        let position = self
            .field
            .as_ref()
            .filter(|previous| FieldKey::of(previous).matches(field))
            .filter(|_| self.eligible(field).is_ok())
            .and_then(|previous| {
                let mut candidates = vec![previous.before.as_str()];
                for landing in self.unlanded.iter().rev() {
                    let Some(rest) = candidates
                        .last()
                        .and_then(|text| text.strip_suffix(landing.text.as_str()))
                    else {
                        break;
                    };
                    candidates.push(rest);
                }
                let window = self.config.lookback_chars() / 2;
                candidates.iter().position(|candidate| {
                    *candidate == field.before
                        || (field.before.chars().count() >= window
                            && candidate.ends_with(field.before.as_str()))
                })
            });
        match position {
            Some(behind) if behind > 0 => {
                let landed = self.unlanded.len() - behind;
                if self.unlanded[landed..]
                    .iter()
                    .any(|landing| landing.at.elapsed() >= LANDING_GRACE)
                {
                    self.forget_ignored(landed, field, out);
                    return false;
                }
                self.unlanded.drain(..landed);
                true
            }
            _ => {
                self.unlanded.clear();
                false
            }
        }
    }

    fn forget_ignored(&mut self, landed: usize, field: &FieldSnapshot, out: &mut Vec<Action>) {
        for landing in self.unlanded.drain(landed..) {
            self.counts.forget_accept(&landing.text, landing.by_word);
        }
        self.last_accept = None;
        self.tell_ignored(&field.app, out);
    }

    pub(super) fn tell_ignored(&mut self, app: &str, out: &mut Vec<Action>) {
        if !self.told_ignored.iter().any(|told| told == app) {
            self.told_ignored.push(app.to_string());
            out.push(Action::AcceptIgnored(app.to_string()));
        }
    }

    fn typed_past(&self, field: &FieldSnapshot) -> bool {
        self.field.as_ref().is_some_and(|previous| {
            FieldKey::of(previous).matches(field) && previous.before != field.before
        })
    }

    fn typed_through(&self, previous: &FieldSnapshot, field: &FieldSnapshot) -> Option<String> {
        let suggestion = self.suggestion()?;
        let typed = field.before.strip_prefix(previous.before.as_str())?;
        if typed.is_empty() || previous.after != field.after {
            return None;
        }
        if self.space_recovery
            && self.armed
            && typed == " "
            && previous.before.ends_with(' ')
            && !previous.before.ends_with("  ")
            && suggestion.starts_with(char::is_alphabetic)
        {
            return Some(next_word(suggestion).to_string());
        }
        let rest = suggestion.strip_prefix(typed)?;
        is_grapheme_boundary(suggestion, typed.len()).then(|| rest.to_string())
    }

    fn word_before_space(&self, previous: &FieldSnapshot, field: &FieldSnapshot) -> Option<Offer> {
        let Phase::Showing(shown) = &self.phase else {
            return None;
        };
        if !self.space_recovery
            || !self.armed
            || !shown.counted
            || shown.reply
            || field.after != previous.after
            || field.mid_line()
            || field.before.strip_prefix(&previous.before) != Some(" ")
            || shown.text.starts_with(char::is_whitespace)
        {
            return None;
        }
        let word = split_partial(&previous.before).1.trim_start();
        let ending = next_word(&shown.text).trim_end();
        if word.is_empty()
            || !crate::style::spaces_words(word)
            || !ending.starts_with(char::is_alphabetic)
        {
            return None;
        }
        Some(Offer {
            correction: Correction {
                word: word.to_string(),
                replacement: format!("{word}{ending}"),
                boundary: " ".into(),
                cue: shown.source.clone(),
            },
            shown_at: shown.shown_at.unwrap_or_else(Instant::now),
            from_completion: true,
            spelled: false,
        })
    }
}
