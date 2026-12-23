use std::time::Instant;

use pith_core::{Chord, KeyAction, Keymap, PressQueue, log_once};
use windows::Win32::Foundation::HWND;

use super::{App, TIMER_KEYS, TIMER_REARM};
use crate::input::hold::{self, Token};
use crate::input::keys::{Binding, Hotkeys, Keys, replay, send_tab_instead, virtual_key};

const REARM_MS: u32 = 60;
const KEYS_WAIT_MS: u32 = 400;
const KEYS_WAIT_MAX_MS: u32 = 1000;
const READS_TO_WAIT: u32 = 3;
const NOT_PASSED: &str = "could not pass a key to the app, which may be running as administrator";

fn keeps_keys_in_order(action: KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Accept | KeyAction::AcceptWord | KeyAction::Dismiss | KeyAction::Trigger
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Hotkey,
    Practice,
}

type Press = pith_core::Press<Origin>;

pub struct Keyboard {
    keys: Keys<Hotkeys>,
    global: bool,
    trigger: bool,
    queue: PressQueue<Origin>,
    held: Option<Token>,
}

impl Keyboard {
    pub fn new(keymap: &Keymap, control: HWND, global: bool) -> Self {
        Self {
            keys: Keys::new(keymap, Hotkeys(control)),
            global,
            trigger: false,
            queue: PressQueue::default(),
            held: None,
        }
    }

    pub fn arm(&mut self, tab_owned: bool) {
        if self.global {
            self.keys.set_tab_owned(tab_owned);
            self.keys.arm();
        }
    }

    pub fn latest_read(&self) -> u64 {
        self.queue.latest()
    }

    pub fn disarm(&mut self) {
        self.keys.disarm();
    }

    pub fn set_trigger(&mut self, on: bool) {
        self.trigger = on;
        if self.global {
            self.keys.set_trigger(on);
        }
    }

    fn hold_trigger(&mut self) {
        self.keys.set_trigger(false);
    }

    fn release_trigger(&mut self) {
        if self.global {
            self.keys.set_trigger(self.trigger);
        }
    }

    pub fn set_dictate(&mut self, on: bool) {
        if self.global {
            self.keys.set_dictate(on);
        }
    }

    pub fn dictate_blocked(&self) -> bool {
        self.global && self.keys.is_blocked(KeyAction::Dictate)
    }

    pub fn ask_blocked(&self) -> bool {
        self.global && self.keys.is_blocked(KeyAction::Ask)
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

    pub fn set_ask(&mut self, on: bool) {
        if self.global {
            self.keys.set_ask(on);
        }
    }

    pub fn rebind(&mut self, keymap: &Keymap) {
        self.keys.rebind(keymap);
    }

    pub fn stop(&mut self) {
        self.held = None;
        self.keys.disarm();
        self.keys.set_trigger(false);
        self.keys.set_toggle(false);
        self.keys.set_dictate(false);
        self.keys.set_listening(false);
        self.keys.set_ask(false);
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
            KeyAction::Ask => self.ask_pressed(),
            _ => self.hotkey(Press {
                action,
                chord,
                at: Instant::now(),
                origin: Origin::Hotkey,
            }),
        }
    }

    pub(super) fn queue_dictation(&mut self, chord: Chord) {
        self.hold(Press {
            action: KeyAction::Dictate,
            chord,
            at: Instant::now(),
            origin: Origin::Hotkey,
        });
    }

    pub(super) fn suggest_now(&mut self) {
        self.hotkey(Press {
            action: KeyAction::Trigger,
            chord: self.engine.config().force_trigger_key,
            at: Instant::now(),
            origin: Origin::Practice,
        });
    }

    fn hotkey(&mut self, press: Press) {
        if self.keyboard.queue.passes_through(&press, &self.engine) {
            self.pass_through(press);
            return;
        }
        self.hold(press);
    }

    fn hold(&mut self, press: Press) {
        if self.keyboard.global && keeps_keys_in_order(press.action) && self.keyboard.held.is_none()
        {
            self.keyboard.held = Some(hold::begin(virtual_key(press.chord.key)));
        }
        let read = self.keyboard.queue.push(press);
        self.reader.request(read);
        self.set_timer(TIMER_KEYS, self.keys_wait_ms());
    }

    fn keys_wait_ms(&self) -> u32 {
        let read = u32::try_from(self.reader.read_ms()).unwrap_or(u32::MAX);
        read.saturating_mul(READS_TO_WAIT)
            .clamp(KEYS_WAIT_MS, KEYS_WAIT_MAX_MS)
    }

    pub(super) fn keys_unanswered(&mut self) {
        self.kill_timer(TIMER_KEYS);
        for press in self.keyboard.queue.take() {
            match (press.action, press.origin) {
                (_, Origin::Practice) => {}
                (KeyAction::Dictate, Origin::Hotkey) => self.dictation_read_timed_out(),
                (_, Origin::Hotkey) => self.pass_through(press),
            }
        }
        self.keyboard.held = None;
    }

    pub(super) fn release_keys(&mut self) {
        self.kill_timer(TIMER_KEYS);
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
                if press.action == KeyAction::Trigger
                    && press.origin == Origin::Hotkey
                    && !self.engine.is_engaged()
                {
                    self.pass_through(press);
                }
            } else {
                self.pass_through(press);
            }
        }
        self.keyboard.held = None;
    }

    fn pass_through(&mut self, press: Press) {
        self.sent(|| replay(&press.chord));
    }

    fn tab_through(&mut self, chord: Chord) {
        self.sent(|| send_tab_instead(&chord));
    }

    fn sent(&mut self, send: impl FnOnce() -> bool) {
        if !self.keyboard.global {
            return;
        }
        self.keyboard.disarm();
        self.keyboard.hold_trigger();
        if !send() {
            log_once(NOT_PASSED);
        }
        self.set_timer(TIMER_REARM, REARM_MS);
    }

    pub(super) fn rearm(&mut self) {
        self.kill_timer(TIMER_REARM);
        self.keyboard.release_trigger();
        if self.engine.is_visible() {
            self.keyboard.arm(self.engine.tab_moves_on());
        }
    }
}
