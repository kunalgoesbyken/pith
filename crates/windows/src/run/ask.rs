use pith_core::{AskReport, Glimpse, Hit, log};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, IsWindow, MSG, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use super::App;
use crate::ask::{AskEvent, AskWindow, MAX_ROWS, Row};
use crate::field::glance::{Look, look_now};
use crate::input::clipboard::copy;
use crate::system::process::{process_name, window_pid};

const REFUSED: &str = "Pith does not read this window.";
const UNREADABLE: &str = "Pith could not read this window.";
const NOTHING: &str = "Pith could not find that on this screen or in recent work.";

pub(super) struct Asking {
    panel: AskWindow,
    source: isize,
    screen: Option<Glimpse>,
    refused: bool,
    hits: Vec<Hit>,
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
    pub(super) fn ask_pressed(&mut self) {
        if !self.engine.config().uses_ask() {
            return;
        }
        if let Some(asking) = self.asking.as_ref().filter(|asking| asking.panel.is_open()) {
            asking.panel.focus();
            return;
        }
        if std::mem::replace(&mut self.reading, true) {
            return;
        }
        let (config, source, inbox) = (
            self.engine.config().clone(),
            self.source,
            self.inbox.clone(),
        );
        let pressed_on = foreground();
        let started = std::thread::Builder::new().spawn(move || {
            let read = std::panic::catch_unwind(|| look_now(source, &config));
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
            log("ask: the foreground window changed during the read");
            return;
        }
        let (screen, refused, status) = match look {
            Look::Seen(glimpse) => {
                let name = self.engine.config().apps.display_name(&glimpse.app);
                let status = format!("Ready to answer about {name}.");
                (Some(glimpse), false, status)
            }
            Look::Refused => (None, true, REFUSED.to_string()),
            Look::Failed => (None, true, UNREADABLE.to_string()),
        };
        match AskWindow::open(
            HWND(window as _),
            &status,
            self.engine.config().hide_from_capture,
        ) {
            Ok(panel) => {
                self.asking = Some(Asking {
                    panel,
                    source: pressed_on,
                    screen,
                    refused,
                    hits: Vec::new(),
                });
            }
            Err(error) => log(&format!("ask window failed: {error}")),
        }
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
        let mut hits = self.engine.ask(question, asking.screen.clone());
        hits.truncate(MAX_ROWS);
        let status = match hits.len() {
            0 if asking.refused => REFUSED.to_string(),
            0 => NOTHING.to_string(),
            1 => "Found 1 place.".to_string(),
            count => format!("Found {count} places."),
        };
        asking
            .panel
            .show(&status, hits.iter().map(row_of).collect());
        self.effects.asked(AskReport {
            refused: asking.refused,
            read_chars: asking
                .screen
                .as_ref()
                .map_or(0, |screen| screen.text.chars().count()),
            hits: hits.clone(),
        });
        asking.hits = hits;
    }

    fn ask_open(&mut self, index: usize) {
        let window = self
            .asking
            .as_ref()
            .and_then(|asking| asking.hits.get(index))
            .and_then(open_window);
        if let Some(window) = window {
            unsafe {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            }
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
