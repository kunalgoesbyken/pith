use std::sync::{Arc, Mutex, PoisonError};

use pith_core::{Chord, Registrar, log};
use pith_shell::{Fault, KeyCapture, Stroke, Verdict};

use super::compositor::Compositor;
use super::typist::Typist;
use crate::host::{NAME, PATH, PRESS};

pub struct Keys {
    compositor: Arc<dyn Compositor>,
    typist: Typist,
    bound: Mutex<Vec<(i32, Chord)>>,
}

fn command(id: i32) -> String {
    format!("dbus-send --session --type=method_call --dest={NAME} {PATH} {NAME}.{PRESS} int32:{id}")
}

impl Keys {
    pub fn new(compositor: Arc<dyn Compositor>, typist: Typist) -> Self {
        Self {
            compositor,
            typist,
            bound: Mutex::default(),
        }
    }

    fn chord_of(&self, id: i32) -> Option<Chord> {
        self.bound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(bound, _)| *bound == id)
            .map(|(_, chord)| *chord)
    }
}

impl Registrar for Keys {
    fn register(&self, id: i32, chord: &Chord) -> bool {
        if !self.compositor.bind(chord, &command(id)) {
            return false;
        }
        self.bound
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((id, *chord));
        true
    }

    fn unregister(&self, id: i32) {
        let mut bound = self.bound.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(index) = bound.iter().position(|(held, _)| *held == id) else {
            return;
        };
        let (_, chord) = bound.remove(index);
        self.compositor.unbind(&chord);
    }
}

impl KeyCapture for Keys {
    fn resolve(&self, stroke: Stroke) -> Option<i32> {
        let id = i32::try_from(stroke.keycode).ok()?;
        self.chord_of(id).map(|_| id)
    }

    fn is_down(&self, _: u32) -> bool {
        false
    }

    fn release(&self, verdict: Verdict, stroke: Stroke) {
        if verdict == Verdict::Consume {
            return;
        }
        let Some(id) = i32::try_from(stroke.keycode).ok() else {
            return;
        };
        let Some(chord) = self.chord_of(id) else {
            return;
        };
        self.compositor.unbind(&chord);
        if let Err(error) = self.typist.press(&chord) {
            log(&format!("key not passed through: {error}"));
        }
        self.compositor.bind(&chord, &command(id));
    }

    fn send_tab_instead(&self, _: &Chord) -> Result<(), Fault> {
        self.typist.press(&Chord::plain(pith_core::Key::Tab))
    }
}
