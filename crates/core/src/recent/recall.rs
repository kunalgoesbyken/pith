use std::collections::HashSet;
use std::time::Instant;

use unicode_segmentation::UnicodeSegmentation;

use super::rank::terms;
use super::{Recent, WINDOW};
use crate::context::budget::fit_lines;
use crate::context::field::FieldKey;
use crate::text::{open_sentence, tail_chars};
use crate::{Config, FieldSnapshot, app_name};

const TITLE_GRAPHEMES: usize = 40;
const LENT_CHARS: usize = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Source {
    pub(super) app: String,
    pub(super) title: String,
}

impl Source {
    fn label(&self) -> String {
        let app = app_name(&self.app);
        let title: String = self.title.graphemes(true).take(TITLE_GRAPHEMES).collect();
        let ellipsis = if title.len() < self.title.len() {
            "\u{2026}"
        } else {
            ""
        };
        if title.is_empty() {
            format!("from {app}")
        } else {
            format!("from {app}: {title}{ellipsis}")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Pick {
    pub(super) text: String,
    pub(super) distinctive: HashSet<String>,
    pub(super) source: Source,
    pub(super) at: Instant,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recalled(Vec<Pick>);

impl Recalled {
    pub(super) fn new(picks: Vec<Pick>) -> Self {
        Self(picks)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|pick| pick.text.as_str())
    }

    pub fn fit(&self, tokens: usize) -> Vec<&str> {
        fit_lines(self.0.iter().map(|pick| pick.text.as_str()), tokens)
    }

    fn stale(&self, now: Instant) -> bool {
        self.0
            .iter()
            .any(|pick| now.saturating_duration_since(pick.at) > WINDOW)
    }

    pub fn source_of(&self, shown: &str, before: &str) -> Option<String> {
        let typed: HashSet<String> = terms(tail_chars(before, LENT_CHARS)).into_iter().collect();
        let fresh: Vec<String> = terms(shown)
            .into_iter()
            .filter(|word| !typed.contains(word))
            .collect();
        self.0
            .iter()
            .find(|pick| fresh.iter().any(|word| pick.distinctive.contains(word)))
            .map(|pick| pick.source.label())
    }
}

struct Held {
    key: FieldKey,
    title: String,
    open: usize,
    recalled: Recalled,
}

#[derive(Default)]
pub struct Recall(Option<Held>);

impl Recall {
    pub fn clear(&mut self) {
        self.0 = None;
    }

    pub fn source_of(&self, field: &FieldSnapshot, shown: &str) -> Option<String> {
        let held = self.0.as_ref().filter(|held| held.key.matches(field))?;
        held.recalled.source_of(shown, &field.before)
    }

    pub fn pick(
        &mut self,
        recent: &Recent,
        field: &FieldSnapshot,
        config: &Config,
        now: Instant,
    ) -> Recalled {
        if !config.uses_recent() || field.is_password || config.is_blocked(&field.app) {
            self.clear();
            return Recalled::default();
        }
        let open = open_sentence(&field.before).len();
        if let Some(held) = &mut self.0
            && held.key.matches(field)
            && held.title == field.window_key
            && open >= held.open
            && !held.recalled.is_empty()
            && !held.recalled.stale(now)
        {
            held.open = open;
            return held.recalled.clone();
        }
        let recalled = recent.select(field, config, now);
        self.0 = Some(Held {
            key: FieldKey::of(field),
            title: field.window_key.clone(),
            open,
            recalled: recalled.clone(),
        });
        recalled
    }
}
