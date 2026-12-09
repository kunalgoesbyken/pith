use std::sync::Arc;

use pith_core::{Chord, Key, Rect};
use pith_shell::Inbox;

use crate::host::{NAME, PATH, PRESS};

mod hyprland;
mod kwin;
mod sway;

const DESKTOP: &str = "XDG_CURRENT_DESKTOP";

pub trait Compositor: Send + Sync {
    fn bind(&self, id: i32, chord: &Chord) -> bool;
    fn unbind(&self, id: i32, chord: &Chord);
    fn focused(&self) -> Option<Rect>;
}

enum Kind {
    Sway,
    Hyprland,
    Kwin,
}

fn kind() -> Option<Kind> {
    if sway::Sway::detect().is_some() {
        Some(Kind::Sway)
    } else if hyprland::Hyprland::detect().is_some() {
        Some(Kind::Hyprland)
    } else if kwin::present() {
        Some(Kind::Kwin)
    } else {
        None
    }
}

pub fn present() -> bool {
    kind().is_some()
}

pub fn detect(inbox: &Inbox) -> Option<Arc<dyn Compositor>> {
    match kind()? {
        Kind::Sway => sway::Sway::detect().map(|sway| Arc::new(sway) as Arc<dyn Compositor>),
        Kind::Hyprland => {
            hyprland::Hyprland::detect().map(|hyprland| Arc::new(hyprland) as Arc<dyn Compositor>)
        }
        Kind::Kwin => kwin::Kwin::start(inbox).map(|kwin| Arc::new(kwin) as Arc<dyn Compositor>),
    }
}

pub fn name() -> String {
    std::env::var(DESKTOP)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this compositor".to_string())
}

pub(super) fn command(id: i32) -> String {
    format!("dbus-send --session --type=method_call --dest={NAME} {PATH} {NAME}.{PRESS} int32:{id}")
}

pub(super) fn keysym(key: Key) -> Option<String> {
    match key {
        Key::Tab => Some("Tab".to_string()),
        Key::Right => Some("Right".to_string()),
        Key::Escape => Some("Escape".to_string()),
        Key::Space => Some("space".to_string()),
        Key::Function(number) => Some(format!("F{number}")),
        Key::Char(letter) if letter.is_ascii_alphanumeric() => {
            Some(letter.to_ascii_lowercase().to_string())
        }
        Key::Char(_) => None,
    }
}

pub(super) fn held<'a>(chord: &Chord, names: [&'a str; 4]) -> Vec<&'a str> {
    let [ctrl, shift, alt, win] = names;
    [
        (chord.ctrl, ctrl),
        (chord.shift, shift),
        (chord.alt, alt),
        (chord.win, win),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| name)
    .collect()
}
