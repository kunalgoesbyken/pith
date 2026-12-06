use std::time::Instant;

use pith_core::{Chord, KeyAction, Keymap, PressQueue};
use windows::Win32::Foundation::HWND;

use super::{App, TIMER_REARM};
use crate::input::keys::{Binding, Hotkeys, Keys, replay, send_tab_instead};

const REARM_MS: u32 = 60;

type Press = pith_core::Press<()>;

pub struct Keyboard {
    keys: Keys<Hotkeys>,
    global: bool,
    queue: PressQueue<()>,
}

impl Keyboard {
    pub fn new(keymap: &Keymap, control: HWND, global: bool) -> Self {
        Self {
            keys: Keys::new(keymap, Hotkeys(control)),
            global,
            queue: PressQueue::default(),
        }
    }

    pub fn arm(&mut self) {
        if self.global {
            self.keys.arm();
        }
    }

    pub fn disarm(&mut self) {
        self.keys.disarm();
    }

    pub fn set_trigger(&mut self, on: bool) {
        if self.global {
            self.keys.set_trigger(on);
        }
    }

    pub fn set_dictate(&mut self, on: bool) {
        if self.global {
            self.keys.set_dictate(on);
        }
    }

    pub fn set_listening(&mut self, on: bool) {
        if self.global {
            self.keys.set_listening(on);
        }
    }

    pub fn set_toggle(&mut self, on: bool) {
        if self.global {
            self.keys.set_toggle(on);
        }
    }

    pub fn rebind(&mut self, keymap: &Keymap) {
        self.keys.rebind(keymap);
    }

    pub fn stop(&mut self) {
        self.keys.disarm();
        self.keys.set_trigger(false);
        self.keys.set_toggle(false);
        self.keys.set_dictate(false);
        self.keys.set_listening(false);
    }

    pub fn serves(&self, served: Option<u64>) -> bool {
        self.queue.serves(served)
    }
}

impl App {
    pub(super) fn hotkey_pressed(&mut self, id: i32) {
        let Some(Binding { action, chord }) = self.keyboard.keys.binding(id) else {
            return;
        };
        match action {
            KeyAction::Toggle => self.toggle(),
            KeyAction::TabThrough => self.tab_through(chord),
            KeyAction::Dictate => self.dictate_pressed(chord),
            KeyAction::Dismiss if self.dictation_listening() => self.abandon_dictation(),
            _ => self.hotkey(Press {
                action,
                chord,
                at: Instant::now(),
                origin: (),
            }),
        }
    }

    pub(super) fn queue_dictation(&mut self, chord: Chord) {
        let read = self.keyboard.queue.push(Press {
            action: KeyAction::Dictate,
            chord,
            at: Instant::now(),
            origin: (),
        });
        self.reader.request(read);
    }

    pub(super) fn suggest_now(&mut self) {
        self.hotkey(Press {
            action: KeyAction::Trigger,
            chord: self.engine.config().force_trigger_key,
            at: Instant::now(),
            origin: (),
        });
    }

    fn hotkey(&mut self, press: Press) {
        if self.keyboard.queue.passes_through(&press, &self.engine) {
            self.pass_through(press);
            return;
        }
        let read = self.keyboard.queue.push(press);
        self.reader.request(read);
    }

    pub(super) fn release_keys(&mut self) {
        for press in self.keyboard.queue.take() {
            if press.action == KeyAction::Dictate {
                self.dictation_field_read();
            } else if let Some(event) = press
                .action
                .event()
                .filter(|_| press.handled_by(&self.engine))
            {
                self.presenter.onboard_tried(press.action);
                self.dispatch(event);
            } else {
                self.pass_through(press);
            }
        }
    }

    fn pass_through(&mut self, press: Press) {
        self.sent(|| replay(&press.chord));
    }

    fn tab_through(&mut self, chord: Chord) {
        self.sent(|| send_tab_instead(&chord));
    }

    fn sent(&mut self, send: impl FnOnce()) {
        if !self.keyboard.global {
            return;
        }
        self.keyboard.disarm();
        send();
        if self.engine.is_visible() {
            self.set_timer(TIMER_REARM, REARM_MS);
        }
    }

    pub(super) fn rearm(&mut self) {
        self.kill_timer(TIMER_REARM);
        if self.engine.is_visible() {
            self.keyboard.arm();
        }
    }
}
