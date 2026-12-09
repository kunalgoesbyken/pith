use std::sync::{Mutex, PoisonError};

use pith_core::{Chord, Key};

pub trait Layout: Send + Sync {
    fn keycode(&self, key: Key) -> Option<u32>;
    fn mask(&self, chord: &Chord) -> Option<u32>;
    fn chord_bits(&self) -> u32;
}

struct Entry {
    id: i32,
    keycode: u32,
    modifiers: u32,
}

pub struct Table<L: Layout> {
    layout: L,
    entries: Mutex<Vec<Entry>>,
}

impl<L: Layout> Table<L> {
    pub fn new(layout: L) -> Self {
        Self {
            layout,
            entries: Mutex::new(Vec::new()),
        }
    }

    pub fn layout(&self) -> &L {
        &self.layout
    }

    pub fn register(&self, id: i32, chord: &Chord) -> bool {
        let (Some(keycode), Some(modifiers)) =
            (self.layout.keycode(chord.key), self.layout.mask(chord))
        else {
            return false;
        };
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Entry {
                id,
                keycode,
                modifiers,
            });
        true
    }

    pub fn unregister(&self, id: i32) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|entry| entry.id != id);
    }

    pub fn resolve(&self, keycode: u32, state: u32) -> Option<i32> {
        let held = state & self.layout.chord_bits();
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|entry| entry.keycode == keycode && entry.modifiers == held)
            .map(|entry| entry.id)
    }

    pub fn holds(&self, keycode: u32) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|entry| entry.keycode == keycode)
    }
}
