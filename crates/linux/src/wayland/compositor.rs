use std::sync::{Arc, OnceLock};

use futures_lite::future::block_on;
use pith_core::{Chord, Key, Rect};
use pith_shell::{Canvas, ISSUES, Inbox, TrayPanel};
use zbus::Connection;

use super::keys::Keystrokes;
use crate::bounded::{DEADLINE, within};
use crate::host::{Autostart, NAME, PATH, PRESS, session_bus};

mod gnome;
mod hyprland;
mod kwin;
mod sway;

const DESKTOP: &str = "XDG_CURRENT_DESKTOP";
const BUS: &str = "org.freedesktop.DBus";
const BUS_PATH: &str = "/org/freedesktop/DBus";
const PRESS_TOOL: &str = "dbus-send";
const TRAY_HOST: &str = "org.kde.StatusNotifierWatcher";
const REPLY_WAIT_MS: u32 = 1000;

pub trait Compositor: Send + Sync {
    fn bind(&self, id: i32, chord: &Chord) -> bool;
    fn unbind(&self, id: i32, chord: &Chord);
    fn focused(&self) -> Option<Rect>;

    fn canvas(&self) -> Option<Box<dyn Canvas>> {
        None
    }

    fn keystrokes(&self) -> Option<Arc<dyn Keystrokes>> {
        None
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Sway,
    Hyprland,
    Kwin,
    Gnome,
}

fn kind() -> Option<Kind> {
    static KIND: OnceLock<Option<Kind>> = OnceLock::new();
    *KIND.get_or_init(probe)
}

fn probe() -> Option<Kind> {
    if sway::Sway::detect().is_some() {
        Some(Kind::Sway)
    } else if hyprland::Hyprland::detect().is_some() {
        Some(Kind::Hyprland)
    } else if kwin::present() {
        Some(Kind::Kwin)
    } else if gnome::present() {
        Some(Kind::Gnome)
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
        Kind::Gnome => gnome::Gnome::start().map(|gnome| Arc::new(gnome) as Arc<dyn Compositor>),
    }
}

async fn owned(connection: &Connection, name: &str) -> zbus::Result<bool> {
    let reply = connection
        .call_method(Some(BUS), BUS_PATH, Some(BUS), "NameHasOwner", &(name,))
        .await?;
    reply.body().deserialize()
}

async fn running(name: &str) -> zbus::Result<bool> {
    let connection = session_bus().await?;
    owned(&connection, name).await
}

fn on_bus(name: &str) -> bool {
    matches!(block_on(within(DEADLINE, running(name))), Some(Ok(true)))
}

pub fn install_gnome_extension() -> Result<String, String> {
    gnome::install()
}

pub fn stale_extension() -> Option<String> {
    match kind()? {
        Kind::Gnome => gnome::stale(),
        _ => None,
    }
}

pub fn panel(inbox: &Inbox, autostart: Option<&Autostart>) -> Option<Box<dyn TrayPanel + Send>> {
    if !matches!(kind()?, Kind::Gnome) || on_bus(TRAY_HOST) {
        return None;
    }
    let panel = gnome::Panel::start(inbox.clone(), autostart.cloned())?;
    Some(Box::new(panel))
}

pub fn is_gnome(name: &str) -> bool {
    name.to_ascii_uppercase().contains("GNOME")
}

pub fn absent(name: &str) -> String {
    if is_gnome(name) {
        return gnome::absent();
    }
    format!(
        "Pith needs {name} to say where windows are and to take key bindings, and only KDE Plasma, sway, Hyprland and GNOME (with Pith's extension) do that so far. Use an X11 session or one of those. See the Linux section of the README. If {name} should work, say so at {ISSUES}."
    )
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| directory.join(tool).is_file())
    })
}

pub fn missing_tool(name: &str) -> Option<String> {
    (matches!(kind()?, Kind::Sway | Kind::Hyprland) && !on_path(PRESS_TOOL)).then(|| {
        format!(
            "Pith binds the accept keys in {name} to a command that runs {PRESS_TOOL}, and {PRESS_TOOL} is not installed. Install the dbus package (dbus-tools on Fedora), then start Pith again. If this is wrong, tell us at {ISSUES}."
        )
    })
}

pub fn name() -> String {
    std::env::var(DESKTOP)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this compositor".to_string())
}

pub(super) fn command(id: i32, rescue: &str) -> String {
    format!(
        "{PRESS_TOOL} --session --print-reply --reply-timeout={REPLY_WAIT_MS} --type=method_call --dest={NAME} {PATH} {NAME}.{PRESS} int32:{id} >/dev/null 2>&1 || {rescue}"
    )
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
