use std::time::{Duration, Instant};

use super::{Action, Engine, Phase};
use crate::civil::SECONDS_PER_MINUTE;
use crate::{AUTO_PAUSE_MINUTES, FieldSnapshot, PauseSpan};

pub(super) const READ_TIME: Duration = Duration::from_millis(500);
const TYPED_AT_ONCE: usize = 12;

impl Engine {
    pub(super) fn was_readable(&self) -> bool {
        matches!(&self.phase, Phase::Showing(shown) if shown.shown_at.is_some_and(|at| at.elapsed() >= READ_TIME))
    }

    pub(super) fn unengaged_app(&self) -> Option<String> {
        let field = self.field.as_ref()?;
        matches!(&self.phase, Phase::Showing(shown) if !shown.engaged).then(|| field.app.clone())
    }

    pub(super) fn typed_past_ghost(previous: &FieldSnapshot, field: &FieldSnapshot) -> bool {
        previous.after == field.after
            && field
                .before
                .strip_prefix(previous.before.as_str())
                .is_some_and(|typed| {
                    let letters = typed.chars().count();
                    (1..=TYPED_AT_ONCE).contains(&letters)
                })
    }

    pub(super) fn note_ignored(&mut self, app: &str, out: &mut Vec<Action>) {
        let limit = self.config.auto_pause_after;
        if self.ignores.ignored(app, limit) {
            out.push(Action::AutoPaused(self.ignores.paused()));
            out.push(Action::Tell(format!(
                "Pith stopped suggesting in {} because you ignored {limit} suggestions in a row. It starts again in {} by itself. To resume now, choose Resume in Pith's menu.",
                self.config.apps.display_name(app),
                PauseSpan::Minutes(AUTO_PAUSE_MINUTES).short_label()
            )));
        }
    }

    pub fn lapse_pauses(&mut self, now: Instant) -> Vec<Action> {
        let mut out = Vec::new();
        let hold = Duration::from_secs(u64::from(AUTO_PAUSE_MINUTES) * SECONDS_PER_MINUTE);
        if self.ignores.lapse(now, hold) {
            out.push(Action::AutoPaused(self.ignores.paused()));
            self.schedule(&mut out);
        }
        out
    }

    pub(super) fn release_ignored(&mut self, out: &mut Vec<Action>) {
        if self.ignores.release_all() {
            out.push(Action::AutoPaused(Vec::new()));
        }
    }

    pub(super) fn on_resume(&mut self, app: &str, out: &mut Vec<Action>) {
        if self.ignores.resume(app) {
            out.push(Action::AutoPaused(self.ignores.paused()));
            self.schedule(out);
        }
    }
}
