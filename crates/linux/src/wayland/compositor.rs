use std::sync::Arc;

use pith_core::{Chord, Key, Rect};

mod hyprland;
mod sway;

const DESKTOP: &str = "XDG_CURRENT_DESKTOP";

pub trait Compositor: Send + Sync {
    fn bind(&self, chord: &Chord, command: &str) -> bool;
    fn unbind(&self, chord: &Chord);
    fn focused(&self) -> Option<Rect>;
}

pub fn detect() -> Option<Arc<dyn Compositor>> {
    if let Some(sway) = sway::Sway::detect() {
        return Some(Arc::new(sway));
    }
    hyprland::Hyprland::detect().map(|hyprland| Arc::new(hyprland) as Arc<dyn Compositor>)
}

pub fn name() -> String {
    std::env::var(DESKTOP)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this compositor".to_string())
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
