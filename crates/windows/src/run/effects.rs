use std::time::Instant;

use pith_core::{
    Action, AskReport, Chord, Completion, Correction, Drawn, Event, Observer, SelectOutcome, log,
    log_completion,
};

use super::{
    App, Inbound, Inbox, InsertMode, LANDING_CHECK_MS, TIMER_DEBOUNCE, TIMER_LANDING, TIMER_REPLACE,
};
use crate::field::reader::Selection;
use crate::input::clipboard::{Trigger, paste_reporting};
use crate::input::hold::{self, Token};

pub struct Effects {
    insert: InsertMode,
    inbox: Inbox,
    observer: Observer,
    pending_debounce: u64,
    pending_replace: u64,
    started: Option<Instant>,
    replacing: Option<Token>,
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
            replacing: None,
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
        self.presenter
            .standing
            .set_skip(self.engine.skip(), self.engine.reading());
        self.refresh();
    }

    pub(super) fn lapse_auto_pauses(&mut self) {
        let actions = self.engine.lapse_pauses(Instant::now());
        if !actions.is_empty() {
            self.apply(actions);
            self.presenter
                .standing
                .set_skip(self.engine.skip(), self.engine.reading());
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
                    let outcome = self.overlay.show(
                        &cuts,
                        placement,
                        &style,
                        hint.as_deref(),
                        label,
                        self.engine.field_bounds(),
                    );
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
                Action::Insert(text) => {
                    self.effects.insert(text);
                    self.set_timer(TIMER_LANDING, LANDING_CHECK_MS);
                }
                Action::AcceptIgnored(app) => self.presenter.notify(&format!(
                    "{app} did not take the text Pith inserted, so it was not counted. If this keeps happening, turn Pith off for this app from the tray menu."
                )),
                Action::AutoPaused(apps) => {
                    log(&format!("auto-paused in {}", apps.join(", ")));
                    self.presenter.standing.set_auto_paused(&apps);
                    self.presenter.set_auto_paused(&apps);
                }
                Action::Tell(text) => self.presenter.notify(&text),
                Action::ArmKeys => self.keyboard.arm(self.engine.tab_moves_on()),
                Action::DisarmKeys => self.keyboard.disarm(),
            }
        }
        if let Some(drawn) = drawn {
            let actions = self.engine.handle(Event::Drawn(drawn));
            self.apply(actions);
        }
    }

    fn replace(&mut self, id: u64, field_id: u64, correction: Correction) {
        self.effects.replacing = hold::current();
        let inbox = self.inbox.clone();
        self.reader.select(Selection {
            field_id,
            text: correction.current(),
            done: Box::new(move |outcome| {
                hold::text_selected(matches!(outcome, SelectOutcome::Selected { .. }));
                inbox.post(Inbound::Selected(id, outcome));
            }),
        });
    }

    pub(super) fn selection_answered(&mut self, id: u64) {
        if self.effects.pending_replace == id {
            self.kill_timer(TIMER_REPLACE);
        }
    }

    pub(super) fn selection_handled(&mut self) {
        self.effects.replacing = None;
    }

    pub(super) fn replace_timed_out(&mut self) {
        self.kill_timer(TIMER_REPLACE);
        self.dispatch(Event::ReplaceTimedOut(self.effects.pending_replace));
        self.selection_handled();
    }

    pub(super) fn landing_check(&mut self) {
        self.kill_timer(TIMER_LANDING);
        self.reader.request(self.keyboard.latest_read());
    }

    fn key_hint(&self) -> Option<String> {
        if self.engine.tab_moves_on() {
            return self
                .prefs
                .saved()
                .key_outside_navigation()
                .as_ref()
                .map(Chord::label);
        }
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
