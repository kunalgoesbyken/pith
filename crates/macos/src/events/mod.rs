mod post;
pub(crate) mod tap;

use pith_core::{Chord, Key, Registrar, log};
use pith_shell::macos::MacLayout;
use pith_shell::{Fault, Inbox, KeyCapture, Layout, Stroke, Table, Verdict};

use crate::consent;

pub(crate) use post::{press, type_text};
pub(crate) use tap::can_create as tap_can_be_created;

pub(crate) struct MacKeys {
    state: &'static tap::State,
}

impl MacKeys {
    pub(crate) fn start(inbox: Inbox) -> Self {
        let state = tap::State::leak(inbox);
        tap::spawn(state);
        tap::watch(state, consent::trusted);
        Self { state }
    }
}

impl Registrar for MacKeys {
    fn register(&self, id: i32, chord: &Chord) -> bool {
        self.state.table.register(id, chord)
    }

    fn unregister(&self, id: i32) {
        self.state.table.unregister(id);
    }
}

impl KeyCapture for MacKeys {
    fn resolve(&self, stroke: Stroke) -> Option<i32> {
        self.state.table.resolve(stroke.keycode, stroke.state)
    }

    fn is_down(&self, keycode: u32) -> bool {
        post::is_down(keycode)
    }

    fn release(&self, verdict: Verdict, stroke: Stroke) {
        if verdict == Verdict::Replay
            && let Err(error) = press(stroke.keycode, u64::from(stroke.state))
        {
            log(&format!("key not replayed: {error}"));
        }
    }

    fn send_tab_instead(&self, _chord: &Chord) -> Result<(), Fault> {
        let tab = MacLayout
            .keycode(Key::Tab)
            .ok_or_else(|| Fault::new("this keyboard has no Tab key"))?;
        press(tab, 0).map_err(Fault::new)
    }
}

pub(crate) fn table() -> Table<MacLayout> {
    Table::new(MacLayout)
}
