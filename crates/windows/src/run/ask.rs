use pith_core::{AskReport, Glimpse, Hit, log};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, IsWindow, MSG, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use super::{App, TIMER_ASK_FOCUS};
use crate::ask::{AskEvent, AskWindow, MAX_ROWS, Row};
use crate::field::glance::{Look, look_now};
use crate::input::clipboard::copy;
use crate::system::process::{process_name, window_pid};

const REFUSED: &str = "Pith does not read this window.";
const WITHHELD: &str = "Pith does not read or search from this window.";
const UNREADABLE: &str = "Pith could not read this window.";
const NOTHING: &str = "Pith could not find that on this screen or in recent work.";
const SWITCHED: &str = "Ask did not open because you switched windows. Press the key again.";
const NOT_OPENED: &str = "Ask did not open. Press the key again.";
const BEHIND: &str = "The Ask window is open but behind other windows. Click it to type.";
const CLOSED: &str = "That window has been closed, so Pith cannot open it.";
const NOT_FORWARD: &str = "Windows would not bring that window forward.";
const FOCUS_RETRY_MS: u32 = 120;
const FOCUS_TRIES: u8 = 5;

enum Screen {
    Read(Glimpse),
    Unread,
    Withheld,
}

pub(super) struct Asking {
    panel: AskWindow,
    source: isize,
    screen: Screen,
    hits: Vec<Hit>,
    focus_tries: u8,
}

fn open_window(hit: &Hit) -> Option<HWND> {
    if hit.remembered || hit.window == 0 {
        return None;
    }
    let window = HWND(hit.window as _);
    let alive = unsafe { IsWindow(Some(window)) }.as_bool();
    let same_app = window_pid(window)
        .and_then(process_name)
        .is_some_and(|name| name == hit.app);
    (alive && same_app).then_some(window)
}

fn row_of(hit: &Hit) -> Row {
    Row {
        label: hit.label.clone(),
        excerpt: hit.excerpt.clone(),
        open: open_window(hit).is_some(),
    }
}

fn copied_text(hits: &[Hit]) -> String {
    hits.iter()
        .map(|hit| format!("{}\n{}", hit.label, hit.excerpt))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

impl App {
    fn reopening(&mut self, front: isize) -> Option<isize> {
        let asking = self
            .asking
            .as_ref()
            .filter(|asking| asking.panel.is_open())?;
        let source = asking.source;
        let on_panel = window_pid(HWND(front as _)) == Some(std::process::id());
        self.close_ask();
        let alive = unsafe { IsWindow(Some(HWND(source as _))) }.as_bool();
        (on_panel && alive).then_some(source)
    }

    pub(super) fn ask_pressed(&mut self) {
        if !self.engine.config().uses_ask() {
            return;
        }
        let front = foreground();
        let target = self.reopening(front);
        if std::mem::replace(&mut self.reading, true) {
            return;
        }
        let (config, source, inbox) = (
            self.engine.config().clone(),
            self.source,
            self.inbox.clone(),
        );
        let pressed_on = if target.is_some() { 0 } else { front };
        let started = std::thread::Builder::new().spawn(move || {
            let read = std::panic::catch_unwind(|| look_now(source, &config, target));
            let (look, window) = read.unwrap_or((Look::Failed, 0));
            inbox.post(super::Inbound::AskRead(look, window, pressed_on));
        });
        if started.is_err() {
            self.reading = false;
            log("ask: could not start the reader");
        }
    }

    pub(super) fn ask_read(&mut self, look: Look, window: isize, pressed_on: isize) {
        self.reading = false;
        if !self.engine.config().uses_ask() {
            return;
        }
        let now = foreground();
        if now != 0 && pressed_on != 0 && now != pressed_on {
            self.presenter.notify(SWITCHED);
            return;
        }
        let (screen, status) = match look {
            Look::Seen(glimpse) => {
                let name = self.engine.config().apps.display_name(&glimpse.app);
                let status = format!("Ready to answer about {name}.");
                (Screen::Read(glimpse), status)
            }
            Look::Withheld => (Screen::Withheld, WITHHELD.to_string()),
            Look::Refused => (Screen::Unread, REFUSED.to_string()),
            Look::Failed => (Screen::Unread, UNREADABLE.to_string()),
        };
        match AskWindow::open(
            HWND(window as _),
            &status,
            self.engine.config().hide_from_capture,
        ) {
            Ok(panel) => {
                self.asking = Some(Asking {
                    panel,
                    source: if pressed_on != 0 { pressed_on } else { window },
                    screen,
                    hits: Vec::new(),
                    focus_tries: 0,
                });
                self.set_timer(TIMER_ASK_FOCUS, FOCUS_RETRY_MS);
            }
            Err(error) => {
                log(&format!("ask window failed: {error}"));
                self.presenter.notify(NOT_OPENED);
            }
        }
    }

    pub(super) fn hold_ask_key(&mut self) {
        let blocked = self.keyboard.ask_blocked();
        if blocked && !self.ask_key_reported {
            let key = self
                .prefs
                .saved()
                .ask_key
                .map_or(String::new(), |key| key.label());
            self.presenter.notify(&format!(
                "Another program is using {key}, so Ask does nothing. Pick another Ask key in Settings, Shortcuts."
            ));
        }
        self.ask_key_reported = blocked;
    }

    pub(super) fn ask_focus(&mut self) {
        self.kill_timer(TIMER_ASK_FOCUS);
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        if asking.panel.is_foreground() || !asking.panel.is_open() {
            return;
        }
        asking.focus_tries += 1;
        if asking.focus_tries > FOCUS_TRIES {
            self.presenter.notify(BEHIND);
            return;
        }
        asking.panel.focus();
        self.set_timer(TIMER_ASK_FOCUS, FOCUS_RETRY_MS);
    }

    pub(super) fn ask_events(&mut self) {
        for event in crate::ask::take_events() {
            match event {
                AskEvent::Submit(question) => self.ask_submitted(&question),
                AskEvent::Open(index) => self.ask_open(index),
                AskEvent::Copy => self.ask_copy(),
                AskEvent::Closed => self.ask_closed(),
            }
        }
    }

    pub(super) fn ask_handles(&self, message: &MSG) -> bool {
        self.asking
            .as_ref()
            .is_some_and(|asking| asking.panel.handles(message))
    }

    pub(super) fn hide_ask_from_capture(&self, hidden: bool) {
        if let Some(asking) = &self.asking {
            asking.panel.hide_from_capture(hidden);
        }
    }

    pub(super) fn close_ask(&mut self) {
        if let Some(asking) = self.asking.take() {
            asking.panel.close();
        }
    }

    fn ask_closed(&mut self) {
        let source = self.asking.as_ref().map(|asking| asking.source);
        self.close_ask();
        let Some(source) = source else {
            return;
        };
        let window = HWND(source as _);
        let current = unsafe { GetForegroundWindow() };
        let free = current.is_invalid() || window_pid(current) == Some(std::process::id());
        if free && unsafe { IsWindow(Some(window)) }.as_bool() {
            unsafe {
                let _ = SetForegroundWindow(window);
            }
        }
    }

    fn ask_submitted(&mut self, question: &str) {
        let Some(asking) = self.asking.as_mut() else {
            return;
        };
        let mut hits = match &asking.screen {
            Screen::Read(glimpse) => self.engine.ask(question, Some(glimpse.clone())),
            Screen::Unread | Screen::Withheld => Vec::new(),
        };
        hits.truncate(MAX_ROWS);
        let status = match hits.len() {
            0 => match asking.screen {
                Screen::Withheld => WITHHELD.to_string(),
                Screen::Unread => REFUSED.to_string(),
                Screen::Read(_) => NOTHING.to_string(),
            },
            1 => "Found 1 place.".to_string(),
            count => format!("Found {count} places."),
        };
        asking
            .panel
            .show(&status, hits.iter().map(row_of).collect());
        self.effects.asked(AskReport {
            refused: !matches!(asking.screen, Screen::Read(_)),
            read_chars: match &asking.screen {
                Screen::Read(screen) => screen.text.chars().count(),
                _ => 0,
            },
            hits: hits.clone(),
        });
        asking.hits = hits;
    }

    fn ask_open(&mut self, index: usize) {
        let Some(hit) = self
            .asking
            .as_ref()
            .and_then(|asking| asking.hits.get(index))
        else {
            return;
        };
        let Some(window) = open_window(hit) else {
            self.presenter.notify(CLOSED);
            return;
        };
        let brought = unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window).as_bool()
        };
        if !brought {
            self.presenter.notify(NOT_FORWARD);
        }
    }

    fn ask_copy(&mut self) {
        if let Some(asking) = &self.asking
            && !asking.hits.is_empty()
            && !copy(&copied_text(&asking.hits))
        {
            log("ask: the clipboard was busy");
        }
    }
}
