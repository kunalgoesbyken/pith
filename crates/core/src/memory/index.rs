use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use super::Item;
use crate::recent::Window;
use crate::style::is_latin;
use crate::{Config, Sources};

pub trait Embed: Send + Sync {
    fn embed(&self, text: &str) -> Vec<f32>;
}

struct Entry {
    item: Item,
    window: Window,
    vector: Vec<f32>,
}

#[derive(Clone, Default)]
pub struct Memory {
    entries: Vec<Arc<Entry>>,
    embedder: Option<Arc<dyn Embed>>,
    sources: Arc<Sources>,
}

impl fmt::Debug for Memory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Memory")
            .field("items", &self.entries.len())
            .field("meaning_search", &self.embedder.is_some())
            .field("connected", &self.sources.len())
            .finish()
    }
}

impl PartialEq for Memory {
    fn eq(&self, other: &Self) -> bool {
        let same_embedder = match (&self.embedder, &other.embedder) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_embedder
            && (Arc::ptr_eq(&self.sources, &other.sources) || self.sources == other.sources)
            && self.entries.len() == other.entries.len()
            && self
                .entries
                .iter()
                .zip(&other.entries)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

impl Memory {
    pub fn new(embedder: Option<Arc<dyn Embed>>) -> Self {
        Self {
            entries: Vec::new(),
            embedder,
            sources: Arc::default(),
        }
    }

    pub fn with_sources(&self, sources: Arc<Sources>) -> Self {
        Self {
            entries: self.entries.clone(),
            embedder: self.embedder.clone(),
            sources,
        }
    }

    pub fn sources(&self) -> Arc<Sources> {
        Arc::clone(&self.sources)
    }

    pub fn connected_len(&self) -> usize {
        self.sources.len()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn has_embedder(&self) -> bool {
        self.embedder.is_some()
    }

    pub fn sync(&self, items: &[Item]) -> Self {
        let known: HashMap<&Item, &Arc<Entry>> = self
            .entries
            .iter()
            .map(|entry| (&entry.item, entry))
            .collect();
        let entries = items
            .iter()
            .map(|item| {
                known
                    .get(item)
                    .map_or_else(|| Arc::new(self.entry(item)), |entry| Arc::clone(entry))
            })
            .collect();
        Self {
            entries,
            embedder: self.embedder.clone(),
            sources: Arc::clone(&self.sources),
        }
    }

    fn entry(&self, item: &Item) -> Entry {
        Entry {
            item: item.clone(),
            window: Window::remembered(&item.app, &item.title, &item.text, item.at),
            vector: self
                .embedder
                .as_ref()
                .filter(|_| is_latin(&item.text))
                .map(|embedder| embedder.embed(&item.text))
                .unwrap_or_default(),
        }
    }

    pub(crate) fn windows(&self, now: u64) -> impl Iterator<Item = &Window> {
        self.entries
            .iter()
            .filter(move |entry| entry.item.fresh(now))
            .map(|entry| &entry.window)
    }

    pub(crate) fn connected<'a>(
        &'a self,
        config: &'a Config,
        now: u64,
    ) -> impl Iterator<Item = &'a Window> + 'a {
        self.sources.used(config, now)
    }

    pub(crate) fn embed(&self, text: &str) -> Option<Vec<f32>> {
        self.embedder
            .as_ref()
            .filter(|_| is_latin(text))
            .map(|embedder| embedder.embed(text))
    }

    pub(crate) fn nearest(
        &self,
        query: &[f32],
        bar: f32,
        limit: usize,
        now: u64,
    ) -> Vec<(&Window, f32)> {
        let mut near: Vec<(&Window, f32)> = self
            .entries
            .iter()
            .filter(|entry| entry.item.fresh(now) && entry.vector.len() == query.len())
            .map(|entry| (&entry.window, dot(&entry.vector, query)))
            .filter(|(_, similarity)| *similarity >= bar)
            .collect();
        near.sort_by(|a, b| b.1.total_cmp(&a.1));
        near.truncate(limit);
        near
    }
}
