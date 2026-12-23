use std::ops::Deref;
use std::rc::Rc;

use pith_core::{Chord, Registrar};

use crate::fault::Fault;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Consume,
    Replay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub keycode: u32,
    pub state: u32,
    pub time: u32,
    pub repeat: bool,
}

pub trait KeyCapture: Registrar {
    fn resolve(&self, stroke: Stroke) -> Option<i32>;
    fn is_down(&self, keycode: u32) -> bool;
    fn release(&self, verdict: Verdict, stroke: Stroke);
    fn send_tab_instead(&self, chord: &Chord) -> Result<(), Fault>;
}

#[derive(Clone)]
pub struct Capture(Rc<dyn KeyCapture>);

impl Capture {
    pub fn new(capture: impl KeyCapture + 'static) -> Self {
        Self(Rc::new(capture))
    }
}

impl Deref for Capture {
    type Target = dyn KeyCapture;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl Registrar for Capture {
    fn register(&self, id: i32, chord: &Chord) -> bool {
        self.0.register(id, chord)
    }

    fn unregister(&self, id: i32) {
        self.0.unregister(id);
    }
}
