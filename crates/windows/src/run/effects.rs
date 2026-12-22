use std::time::Instant;

use pith_core::{
    Action, AskReport, Chord, Completion, Correction, Drawn, Event, Observer, log, log_completion,
};

use super::{App, Inbound, Inbox, InsertMode, TIMER_DEBOUNCE, TIMER_REPLACE};
use crate::field::reader::Selection;
use crate::input::clipboard::{Trigger, paste_reporting};

pub struct Effects {
    insert: InsertMode,
    inbox: Inbox,
    observer: Observer,
    pending_debounce: u64,
    pending_replace: u64,
    started: Option<Instant>,
}

impl Effects {
    pub fn new(insert: InsertMode, inbox: Inbox, observer: Observer) -> Self {
        Self {
            insert,
            inbox,
            observer,
            pending_debounce: 0,
            pending_replace: 0,
            started: None,
        }
    }

    pub fn insert(&self, text: String) {
        match &self.insert {
            InsertMode::Paste => {
                let inbox = self.inbox.clone();
                paste_reporting(text, Trigger::Chord, move || {
                    inbox.post(Inbound::InsertFailed)
                });
            }
            InsertMode::Custom(insert) => insert(text),
        }
    }

    pub fn asked(&self, report: AskReport) {
        self.observer.observe_asked(report);
    }

    pub fn log_result(&mut self, result: &Result<Completion, String>) {
        log_completion(self.started.take(), result);
    }
}

impl App {
    pub(super) fn dispatch(&mut self, event: Event) {
        let actions = self.engine.handle(event);
        self.apply(actions);
        self.presenter.standing.set_skip(self.engine.skip());
        self.refresh();
    }

    pub(super) fn lapse_auto_pauses(&mut self) {
        let actions = self.engine.lapse_pauses(Instant::now());
        if !actions.is_empty() {
            self.apply(actions);
            self.presenter.standing.set_skip(self.engine.skip());
            self.refresh();
        }
    }

    fn apply(&mut self, actions: Vec<Action>) {
        let mut drawn = None;
        for action in actions {
            self.effects.observer.observe(&action);
            match action {
                Action::ScheduleDebounce {
                    generation,
                    delay_ms,
                } => {
                    self.effects.pending_debounce = generation;
                    self.set_timer(TIMER_DEBOUNCE, delay_ms as u32);
                }
                Action::StartCompletion {
                    generation,
                    request,
                } => {
                    self.effects.started = Some(Instant::now());
                    self.worker.submit(generation, request);
                }
                Action::CancelCompletion => self.worker.cancel(),
                Action::Warm(request) => self.worker.warm(request),
                Action::CheckSpelling {
                    generation,
                    language,
                    word,
                } => {
                    if let Some(speller) = &self.speller {
                        speller.check(generation, language, word);
                    }
                }
                Action::Offer {
                    correction,
                    placement,
                } => {
                    let source = correction.cue.as_ref().map(|cue| cue.label.as_str());
                    let outcome = self.overlay.offer(&correction.label(), placement, source);
                    self.effects
                        .observer
                        .observe_offered(outcome, correction, placement);
                    drawn = Some(outcome);
                }
                Action::Replace {
                    id,
                    field_id,
                    correction,
                } => self.replace(id, field_id, correction),
                Action::ArmReplaceTimeout { id, delay_ms } => {
                    self.effects.pending_replace = id;
                    self.set_timer(TIMER_REPLACE, delay_ms as u32);
                }
                Action::Overwrite(text) => self.effects.insert(text),
                Action::Collapse { field_id, text } => self.reader.collapse(field_id, text),
                Action::Show {
                    cuts,
                    placement,
                    style,
                    source,
                } => {
                    let hint = self.key_hint();
                    let label = source.as_ref().map(|source| source.label.as_str());
                    let outcome =
                        self.overlay
                            .show(&cuts, placement, &style, hint.as_deref(), label);
                    if matches!(outcome, Drawn::Shown(_)) {
                        self.presenter
                            .standing
                            .note_source(source.as_ref(), Instant::now());
                    }
                    self.effects
                        .observer
                        .observe_shown(outcome, cuts, placement, style, source);
                    drawn = Some(outcome);
                }
                Action::Learn(sample) => self.learn(sample),
                Action::Noticed(sign_off) => self.note_sign_off(sign_off),
                Action::Asked(_) => {}
                Action::SkipWord(word) => self.skip_word(word),
                Action::Remember(notes) => self.remember(notes),
                Action::Hide => self.overlay.hide(),
                Action::Insert(text) => self.effects.insert(text),
                Action::AutoPaused(apps) => {
                    log(&format!("auto-paused in {}", apps.join(", ")));
                    self.presenter.set_auto_paused(&apps);
                }
                Action::Tell(text) => self.presenter.notify(&text),
                Action::ArmKeys => self.keyboard.arm(),
                Action::DisarmKeys => self.keyboard.disarm(),
            }
        }
        if let Some(drawn) = drawn {
            let actions = self.engine.handle(Event::Drawn(drawn));
            self.apply(actions);
        }
    }

    fn replace(&mut self, id: u64, field_id: u64, correction: Correction) {
        let inbox = self.inbox.clone();
        self.reader.select(Selection {
            field_id,
            text: correction.current(),
            done: Box::new(move |outcome| inbox.post(Inbound::Selected(id, outcome))),
        });
    }

    pub(super) fn selection_answered(&mut self, id: u64) {
        if self.effects.pending_replace == id {
            self.kill_timer(TIMER_REPLACE);
        }
    }

    pub(super) fn replace_timed_out(&mut self) {
        self.kill_timer(TIMER_REPLACE);
        self.dispatch(Event::ReplaceTimedOut(self.effects.pending_replace));
    }

    fn key_hint(&self) -> Option<String> {
        let mut seen = self.presenter.recorded();
        seen.add(self.engine.counts());
        if !seen.needs_key_hint() {
            return None;
        }
        self.prefs.saved().accept_keys.first().map(Chord::label)
    }

    pub(super) fn debounce_elapsed(&mut self) {
        self.kill_timer(TIMER_DEBOUNCE);
        self.dispatch(Event::DebounceElapsed(self.effects.pending_debounce));
    }
}
