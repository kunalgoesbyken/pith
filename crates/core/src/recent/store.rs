use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use super::WINDOW;
use super::glimpse::{Glimpse, admits, may_ask, snippets};
use super::rank::terms;
use crate::context::title;
use crate::memory::{Forgetting, Item};
use crate::sources::SNIPPETS_PER_ENTRY;
use crate::{AppCatalog, Config};

const MAX_WINDOWS: usize = 16;
const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_FORGOTTEN: usize = 2000;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Snippet {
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

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub(super) app: String,
    pub(super) title: String,
    pub(super) full_title: String,
    pub(super) snippets: Vec<Snippet>,
    pub(super) at: Option<Instant>,
    pub(super) noted: Option<u64>,
    pub(super) connected: bool,
    pub(super) handle: isize,
}

impl Window {
    pub(crate) fn standing(app: &str, lines: &[String]) -> Self {
        Self {
            app: app.to_string(),
            title: String::new(),
            full_title: String::new(),
            snippets: lines.iter().cloned().map(Snippet::new).collect(),
            at: None,
            noted: None,
            connected: false,
            handle: 0,
        }
    }

    pub(crate) fn remembered(app: &str, title: &str, text: &str, noted: u64) -> Self {
        Self {
            app: app.to_string(),
            title: title.to_string(),
            full_title: String::new(),
            snippets: vec![Snippet::new(text.to_string())],
            at: None,
            noted: Some(noted),
            connected: false,
            handle: 0,
        }
    }

    pub(crate) fn connected(app: &str, title: &str, text: &str) -> Option<Self> {
        let snippets: Vec<Snippet> = snippets(text)
            .into_iter()
            .take(SNIPPETS_PER_ENTRY)
            .map(Snippet::new)
            .collect();
        (!snippets.is_empty()).then(|| Self {
            app: app.to_string(),
            title: title.to_string(),
            full_title: String::new(),
            snippets,
            at: None,
            noted: None,
            connected: true,
            handle: 0,
        })
    }

    pub(super) fn is_standing(&self) -> bool {
        self.at.is_none() && self.noted.is_none() && !self.connected
    }

    fn is_live(&self, now: Instant) -> bool {
        self.at
            .is_none_or(|at| now.saturating_duration_since(at) <= WINDOW)
    }

    fn bytes(&self) -> usize {
        self.title.len()
            + self.full_title.len()
            + self.snippets.iter().map(|s| s.text.len()).sum::<usize>()
    }
}

#[derive(Default)]
pub struct Recent {
    windows: Vec<Window>,
    forgotten: VecDeque<String>,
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
            .filter(move |window| window.is_live(now))
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        let before = self.windows.len();
        self.windows.retain(|window| window.is_live(now));
        self.windows.len() != before
    }

    pub fn forget_excluded(&mut self, config: &Config) -> bool {
        let before = self.windows.len();
        self.windows.retain(|window| {
            !config.is_blocked(&window.app)
                && config.remembers(&window.app)
                && !config.hides_title(&window.title)
                && !config.hides_title(&window.full_title)
        });
        self.windows.len() != before
    }

    pub fn forget(&mut self, scope: &Forgetting, apps: &AppCatalog, now: Instant) -> bool {
        let before = self.windows.len() + self.snippet_count();
        let texts = scope.text_keys();
        let mut gone: Vec<String> = texts.clone();
        for window in &mut self.windows {
            let whole = scope.covers_place(apps, &window.app, &window.title)
                || window
                    .at
                    .is_some_and(|at| scope.covers_age(now.saturating_duration_since(at)));
            if whole {
                gone.extend(
                    window
                        .snippets
                        .iter()
                        .map(|snippet| Item::key_of(&snippet.text)),
                );
                window.snippets.clear();
            } else if !texts.is_empty() {
                window
                    .snippets
                    .retain(|snippet| !texts.contains(&Item::key_of(&snippet.text)));
            }
        }
        self.windows.retain(|window| !window.snippets.is_empty());
        for key in gone {
            self.forgotten.retain(|kept| *kept != key);
            self.forgotten.push_back(key);
        }
        while self.forgotten.len() > MAX_FORGOTTEN {
            self.forgotten.pop_front();
        }
        self.windows.len() + self.snippet_count() != before
    }

    fn snippet_count(&self) -> usize {
        self.windows
            .iter()
            .map(|window| window.snippets.len())
            .sum()
    }

    pub fn see(&mut self, glimpse: Glimpse, config: &Config) {
        let admitted = admits(config, &glimpse.app, &glimpse.title);
        self.keep(glimpse, config, admitted);
    }

    pub fn see_for_ask(&mut self, glimpse: Glimpse, config: &Config) {
        let admitted = may_ask(config, &glimpse.app, &glimpse.title);
        self.keep(glimpse, config, admitted);
    }

    fn keep(&mut self, glimpse: Glimpse, config: &Config, admitted: bool) {
        let title = title::key(&glimpse.title);
        let full_title = title::whole(&glimpse.title);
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
            .filter(|snippet| !self.forgotten.contains(&Item::key_of(snippet)))
            .map(Snippet::new)
            .collect();
        self.windows.retain(|window| !same(window));
        if snippets.is_empty() {
            return;
        }
        self.windows.push(Window {
            app: glimpse.app,
            title,
            full_title,
            snippets,
            at: Some(glimpse.at),
            noted: None,
            connected: false,
            handle: glimpse.window,
        });
        while self.windows.len() > MAX_WINDOWS || self.bytes() > MAX_TEXT_BYTES {
            self.windows.remove(0);
        }
    }
}
