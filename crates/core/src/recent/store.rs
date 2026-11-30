use std::collections::{HashMap, HashSet};
use std::time::Instant;

use super::glimpse::{Glimpse, MAX_TITLE_CHARS, admits, snippets};
use super::rank::terms;
use super::{Recalled, WINDOW};
use crate::Config;
use crate::context::title;

const MAX_WINDOWS: usize = 16;
const MAX_TEXT_BYTES: usize = 64 * 1024;

pub(super) struct Snippet {
    pub(super) text: String,
    pub(super) tf: HashMap<String, u16>,
    pub(super) len: usize,
}

impl Snippet {
    fn new(text: String) -> Self {
        let mut tf: HashMap<String, u16> = HashMap::new();
        let mut len = 0;
        for term in terms(&text) {
            let count = tf.entry(term).or_default();
            *count = count.saturating_add(1);
            len += 1;
        }
        Self { text, tf, len }
    }
}

pub(super) struct Window {
    pub(super) app: String,
    pub(super) title: String,
    pub(super) snippets: Vec<Snippet>,
    pub(super) at: Instant,
}

impl Window {
    fn bytes(&self) -> usize {
        self.title.len() + self.snippets.iter().map(|s| s.text.len()).sum::<usize>()
    }
}

#[derive(Default)]
pub struct Recent {
    windows: Vec<Window>,
}

impl Recent {
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn windows(&self) -> usize {
        self.windows.len()
    }

    pub fn bytes(&self) -> usize {
        self.windows.iter().map(Window::bytes).sum()
    }

    pub fn clear(&mut self) {
        self.windows.clear();
    }

    pub(super) fn live(&self, now: Instant) -> impl Iterator<Item = &Window> {
        self.windows
            .iter()
            .filter(move |window| now.saturating_duration_since(window.at) <= WINDOW)
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.windows.len();
        self.windows
            .retain(|window| now.saturating_duration_since(window.at) <= WINDOW);
        self.windows.len() != before
    }

    pub fn forget_blocked(&mut self, config: &Config) -> bool {
        let before = self.windows.len();
        self.windows
            .retain(|window| !config.is_blocked(&window.app));
        self.windows.len() != before
    }

    pub fn see(&mut self, glimpse: Glimpse, config: &Config) {
        let admitted = admits(config, &glimpse.app, &glimpse.title);
        let raw: String = glimpse.title.chars().take(MAX_TITLE_CHARS).collect();
        let title = title::clean(&raw, "");
        let same = |window: &Window| {
            config.apps.same_app(&window.app, &glimpse.app) && window.title == title
        };
        self.expire(glimpse.at);
        if !admitted {
            self.windows.retain(|window| !same(window));
            return;
        }
        let known: HashSet<String> = self
            .windows
            .iter()
            .filter(|window| !same(window))
            .flat_map(|window| window.snippets.iter().map(|s| s.text.to_lowercase()))
            .collect();
        let snippets: Vec<Snippet> = snippets(&glimpse.text)
            .into_iter()
            .filter(|snippet| !known.contains(&snippet.to_lowercase()))
            .map(Snippet::new)
            .collect();
        self.windows.retain(|window| !same(window));
        if snippets.is_empty() {
            return;
        }
        self.windows.push(Window {
            app: glimpse.app,
            title,
            snippets,
            at: glimpse.at,
        });
        while self.windows.len() > MAX_WINDOWS || self.bytes() > MAX_TEXT_BYTES {
            self.windows.remove(0);
        }
    }

    pub fn select(&self, field: &crate::FieldSnapshot, config: &Config, now: Instant) -> Recalled {
        super::rank::select(self, field, config, now)
    }
}
