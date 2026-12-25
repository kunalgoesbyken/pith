mod accept;
mod ask;
mod auto_pause;
mod completion;
mod correction;
mod dismissal;
mod events;
mod fact;
mod ignore;
mod replacing;
mod show;
#[cfg(test)]
mod tests;
mod trigger;
mod typing;

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

use crate::about::Notice;
use crate::context::field::FieldKey;
use crate::memory::Writer;
use crate::session::stats::Counts;
use crate::style::Harvest;
use crate::text::typo::{Declined, Finished};
use crate::{Config, FieldSnapshot, Memory, Profile, Recall, Recent, StyleMemory};
pub use accept::LANDING_GRACE;
use accept::{Landing, Span};
pub use ask::MAX_ASK_HITS;
use correction::Offer;
use dismissal::Dismissal;
pub use events::{Action, AskReport, Event};
use ignore::IgnoreTracker;
use replacing::Replacing;
pub use replacing::SelectOutcome;
use show::Shown;
use trigger::Asked;

enum Phase {
    Idle,
    Requested,
    Checking(Finished),
    Offering(Offer),
    Showing(Shown),
}

pub struct Engine {
    config: Config,
    field: Option<FieldSnapshot>,
    generation: u64,
    phase: Phase,
    sent: Option<String>,
    space_recovery: bool,
    dismissed: Option<Dismissal>,
    unanswered: Option<Dismissal>,
    crowded_at: Option<(FieldKey, String)>,
    armed: bool,
    ignores: IgnoreTracker,
    forced: Option<Asked>,
    unlanded: Vec<Landing>,
    last_accept: Option<(FieldKey, String)>,
    told_ignored: Vec<String>,
    replacing: Option<Replacing>,
    overwriting: Option<(u64, String)>,
    replaced: u64,
    declined: Declined,
    unspelled: Option<Finished>,
    counts: Counts,
    style: Arc<StyleMemory>,
    harvest: Harvest,
    recent: Recent,
    about: Arc<Profile>,
    memory: Arc<Memory>,
    writer: Writer,
    notice: Notice,
    recall: RefCell<Recall>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        let ignores = IgnoreTracker::new(config.apps);
        Self {
            config,
            field: None,
            generation: 0,
            phase: Phase::Idle,
            sent: None,
            space_recovery: false,
            dismissed: None,
            unanswered: None,
            crowded_at: None,
            armed: false,
            ignores,
            forced: None,
            unlanded: Vec::new(),
            last_accept: None,
            told_ignored: Vec::new(),
            replacing: None,
            overwriting: None,
            replaced: 0,
            declined: Declined::default(),
            unspelled: None,
            counts: Counts::default(),
            style: Arc::default(),
            harvest: Harvest::default(),
            recent: Recent::default(),
            about: Arc::default(),
            memory: Arc::default(),
            writer: Writer::default(),
            notice: Notice::default(),
            recall: RefCell::default(),
        }
    }

    pub fn with_space_recovery(mut self) -> Self {
        self.space_recovery = true;
        self
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    pub fn take_counts(&mut self) -> Counts {
        let mut taken = std::mem::take(&mut self.counts);
        for landing in &self.unlanded {
            taken.forget_accept(&landing.text, landing.by_word);
            self.counts.record_accept(&landing.text, landing.by_word);
        }
        taken
    }

    pub fn tab_moves_on(&self) -> bool {
        self.field.as_ref().is_some_and(|field| field.tab_moves_on)
    }

    pub fn reading(&self) -> bool {
        self.field.is_some()
    }

    pub fn field_bounds(&self) -> Option<crate::Rect> {
        self.field.as_ref().and_then(|field| field.bounds)
    }

    pub fn recent(&self) -> &Recent {
        &self.recent
    }

    pub fn forget_stale(&mut self, now: Instant) -> bool {
        let dropped = self.recent.expire(now);
        if dropped {
            self.recall.get_mut().clear();
        }
        dropped
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn suggestion(&self) -> Option<&str> {
        match &self.phase {
            Phase::Showing(shown) => Some(&shown.text),
            Phase::Idle | Phase::Requested | Phase::Checking(_) | Phase::Offering(_) => None,
        }
    }

    pub fn is_visible(&self) -> bool {
        matches!(self.phase, Phase::Showing(_) | Phase::Offering(_))
    }

    pub fn is_engaged(&self) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Checking(_))
    }

    fn is_idle(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    fn wipe_recent(&mut self) {
        self.last_accept = None;
        self.recent.clear();
        self.recall.get_mut().clear();
        self.sent = None;
    }

    fn apply_recent_policy(&mut self) {
        if self.config.uses_recent() {
            self.recent.forget_excluded(&self.config);
            self.recall.get_mut().clear();
        } else {
            self.wipe_recent();
        }
    }

    pub fn handle(&mut self, event: Event) -> Vec<Action> {
        let mut out = Vec::new();
        match event {
            Event::Field(None) => self.on_field_lost(&mut out),
            Event::Field(Some(field)) => self.on_field(field, &mut out),
            Event::DebounceElapsed(generation) => self.on_debounce(generation, &mut out),
            Event::Completed { generation, result } => {
                self.on_completed(generation, result, &mut out)
            }
            Event::Accept => self.on_accept(Span::of_tab(self.config.tab_accepts), &mut out),
            Event::AcceptWord => self.on_accept(Span::Word, &mut out),
            Event::InsertFailed => self.on_insert_failed(&mut out),
            Event::Dismiss => self.on_dismiss(&mut out),
            Event::Drawn(drawn) => self.on_drawn(drawn, &mut out),
            Event::Spelled {
                generation,
                spelling,
            } => self.on_spelled(generation, spelling, &mut out),
            Event::Selected { id, outcome } => self.on_selected(id, outcome, &mut out),
            Event::ReplaceTimedOut(id) => self.on_replace_timeout(id, &mut out),
            Event::Trigger => self.on_trigger(&mut out),
            Event::Resume(app) => self.on_resume(&app, &mut out),
            Event::Style(memory) => self.style = memory,
            Event::About(profile) if profile != self.about => {
                self.about = profile;
                self.recall.get_mut().clear();
                self.reset(&mut out);
                self.schedule(&mut out);
            }
            Event::About(_) => {}
            Event::Memory(memory) => {
                let removed = memory.len() < self.memory.len()
                    || memory.connected_len() < self.memory.connected_len();
                self.memory = memory;
                self.recall.get_mut().clear();
                if removed {
                    self.reset(&mut out);
                    self.schedule(&mut out);
                }
            }
            Event::Seen(glimpse) => {
                let notes = crate::memory::seen(&glimpse, &self.config);
                if !notes.is_empty() {
                    out.push(Action::Remember(notes));
                }
                self.recent.see(glimpse, &self.config);
                self.recall.get_mut().clear();
            }
            Event::Forget(scope) => {
                self.recent.forget(&scope, self.config.apps, Instant::now());
                self.recall.get_mut().clear();
                self.harvest.clear();
                self.writer.clear();
                self.reset(&mut out);
                self.schedule(&mut out);
            }
            Event::Wipe => self.wipe_recent(),
            Event::SetConfig(config) => {
                self.config = *config;
                if self.config.auto_pause_after == 0 {
                    self.release_ignored(&mut out);
                }
                self.last_accept = None;
                self.apply_recent_policy();
                self.harvest.clear();
                self.writer.clear();
                self.notice.clear();
                self.reset(&mut out);
                self.schedule(&mut out);
            }
        }
        out
    }
}
