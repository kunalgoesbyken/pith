use std::collections::HashSet;
use std::time::Instant;

use unicode_segmentation::UnicodeSegmentation;

use super::RECALL_TOKENS;
use super::rank::{select, terms};
use super::{Recent, WINDOW};
use crate::context::budget::fit_each;
use crate::context::field::FieldKey;
use crate::text::{open_sentence, tail_chars};
use crate::{ABOUT_SOURCE, Config, FieldSnapshot, Memory, Profile, SignOff};

const TITLE_GRAPHEMES: usize = 40;
const LENT_CHARS: usize = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Source {
    pub(super) name: String,
    pub(super) title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remembered {
    pub text: String,
    pub app: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribution {
    pub label: String,
    pub item: Option<Remembered>,
}

const DRAFT_LABEL: &str = "draft, read it before you send it";

impl Attribution {
    pub fn draft() -> Self {
        Self {
            label: DRAFT_LABEL.to_string(),
            item: None,
        }
    }
}

impl Source {
    pub(super) fn label(&self) -> String {
        let app = &self.name;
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
    pub(super) item: Option<Remembered>,
    pub(super) at: Option<Instant>,
}

impl Pick {
    fn attributed(&self) -> (&str, Attribution) {
        let attribution = Attribution {
            label: self.source.label(),
            item: self.item.clone(),
        };
        (self.text.as_str(), attribution)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recalled(Vec<Pick>);

impl Recalled {
    pub(super) fn new(picks: Vec<Pick>) -> Self {
        let fits = fit_each(picks.iter().map(|pick| pick.text.as_str()), RECALL_TOKENS);
        Self(
            picks
                .into_iter()
                .enumerate()
                .filter(|(index, _)| fits.contains(index))
                .map(|(_, pick)| pick)
                .collect(),
        )
    }

    pub(crate) fn standing(profile: &Profile) -> Self {
        let source = Source {
            name: ABOUT_SOURCE.to_string(),
            title: String::new(),
        };
        Self::new(
            profile
                .lines()
                .iter()
                .map(|line| Pick {
                    text: line.clone(),
                    distinctive: HashSet::new(),
                    source: source.clone(),
                    item: None,
                    at: None,
                })
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|pick| pick.text.as_str())
    }

    pub fn evidence(&self) -> impl Iterator<Item = (&str, Attribution)> {
        self.0.iter().map(Pick::attributed)
    }

    pub fn recent_evidence(&self) -> impl Iterator<Item = (&str, Attribution)> {
        self.0
            .iter()
            .filter(|pick| pick.at.is_some())
            .map(Pick::attributed)
    }

    pub fn fit(&self, tokens: usize) -> Vec<&str> {
        let fits = fit_each(self.0.iter().map(|pick| pick.text.as_str()), tokens);
        fits.into_iter()
            .rev()
            .map(|index| self.0[index].text.as_str())
            .collect()
    }

    fn stale(&self, now: Instant) -> bool {
        self.0.iter().any(|pick| {
            pick.at
                .is_some_and(|at| now.saturating_duration_since(at) > WINDOW)
        })
    }

    pub fn source_of(&self, shown: &str, before: &str) -> Option<Attribution> {
        self.attribute(shown, tail_chars(before, LENT_CHARS))
    }

    fn attribute(&self, shown: &str, known: &str) -> Option<Attribution> {
        let typed: HashSet<String> = terms(known).into_iter().collect();
        let fresh: Vec<String> = terms(shown)
            .into_iter()
            .filter(|word| !typed.contains(word))
            .collect();
        self.0
            .iter()
            .find(|pick| fresh.iter().any(|word| pick.distinctive.contains(word)))
            .map(|pick| Attribution {
                label: pick.source.label(),
                item: pick.item.clone(),
            })
    }
}

fn sign_off_pick(sign_off: &SignOff) -> Pick {
    Pick {
        text: sign_off.example(),
        distinctive: terms(&sign_off.name).into_iter().collect(),
        source: Source {
            name: ABOUT_SOURCE.to_string(),
            title: String::new(),
        },
        item: None,
        at: None,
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

    pub fn source_of(&self, field: &FieldSnapshot, shown: &str) -> Option<Attribution> {
        let held = self.0.as_ref().filter(|held| held.key.matches(field))?;
        held.recalled.source_of(shown, &field.before)
    }

    pub fn source_of_reply(&self, field: &FieldSnapshot, shown: &str) -> Option<Attribution> {
        let held = self.0.as_ref().filter(|held| held.key.matches(field))?;
        let known = std::iter::once(tail_chars(&field.before, LENT_CHARS))
            .chain(field.nearby.lines())
            .collect::<Vec<_>>()
            .join("\n");
        held.recalled.attribute(shown, &known)
    }

    pub fn peek(
        &self,
        stores: (&Recent, &Profile, &Memory),
        field: &FieldSnapshot,
        config: &Config,
        now: Instant,
    ) -> Recalled {
        if !config.uses_recall() || field.is_password || config.is_blocked(&field.app) {
            return Recalled::default();
        }
        select(stores, field, config, now)
    }

    fn hold(&mut self, field: &FieldSnapshot, open: usize, recalled: Recalled) -> Recalled {
        self.0 = Some(Held {
            key: FieldKey::of(field),
            title: field.window_key.clone(),
            open,
            recalled: recalled.clone(),
        });
        recalled
    }

    pub fn pick(
        &mut self,
        stores: (&Recent, &Profile, &Memory),
        field: &FieldSnapshot,
        config: &Config,
        now: Instant,
    ) -> Recalled {
        if !config.uses_recall() || field.is_password || config.is_blocked(&field.app) {
            self.clear();
            return Recalled::default();
        }
        if config.uses_about()
            && let Some(sign_off) = stores.1.sign_off_for(&field.before)
        {
            return self.hold(
                field,
                usize::MAX,
                Recalled::new(vec![sign_off_pick(&sign_off)]),
            );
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
        let recalled = select(stores, field, config, now);
        self.hold(field, open, recalled)
    }
}
