use std::sync::Arc;
use std::time::Duration;

use async_io::Timer;
use futures_lite::future::block_on;
use pith_core::{Chord, Point, Rect, Size, log};
use pith_shell::{Canvas, Fault, ISSUES};
use serde::Serialize;
use zbus::zvariant::DynamicType;
use zbus::{Connection, Message};

use super::{Compositor, held, keysym, on_bus, owned};
use crate::bounded::{DEADLINE, STARTUP_DEADLINE, within};
use crate::host::{owned_connection, session_bus};
use crate::wayland::keys::Keystrokes;

mod install;

pub use install::run as install;

const SHELL: &str = "org.pith.Shell";
const PATH: &str = "/org/pith/Shell";
const APPEARANCE_POLL: Duration = Duration::from_millis(250);
const ACCELERATOR_MODIFIERS: [&str; 4] = ["<Control>", "<Shift>", "<Alt>", "<Super>"];
const KEY_MODIFIERS: [&str; 4] = ["Control_L", "Shift_L", "Alt_L", "Super_L"];

struct Link {
    connection: Connection,
}

impl Link {
    fn call<B>(&self, member: &str, body: &B) -> Result<Message, Fault>
    where
        B: Serialize + DynamicType,
    {
        let call = self
            .connection
            .call_method(Some(SHELL), PATH, Some(SHELL), member, body);
        match block_on(within(DEADLINE, call)) {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(error)) => Err(Fault::of(error)),
            None => Err(Fault::new(format!(
                "the GNOME Shell extension did not answer {member}"
            ))),
        }
    }
}

pub struct Gnome {
    link: Arc<Link>,
}

struct Screen {
    link: Arc<Link>,
    shown: bool,
}

struct Typed {
    link: Arc<Link>,
}

fn accelerator(chord: &Chord) -> Option<String> {
    let key = keysym(chord.key)?;
    Some(format!(
        "{}{key}",
        held(chord, ACCELERATOR_MODIFIERS).concat()
    ))
}

async fn appears() -> zbus::Result<()> {
    let connection = session_bus().await?;
    while !owned(&connection, SHELL).await? {
        Timer::after(APPEARANCE_POLL).await;
    }
    Ok(())
}

pub fn present() -> bool {
    if install::placed() {
        return matches!(block_on(within(STARTUP_DEADLINE, appears())), Some(Ok(())));
    }
    on_bus(SHELL)
}

pub fn absent() -> String {
    let uuid = install::uuid().unwrap_or_default();
    if install::placed() {
        return format!(
            "Pith's GNOME Shell extension ({uuid}) is installed but GNOME Shell is not running it. GNOME Shell loads extensions when you log in, so log out and back in. If that does not help, run `gnome-extensions info {uuid}` to see why. If it stays stuck, tell us at {ISSUES}/133."
        );
    }
    format!(
        "On GNOME, Pith needs its own GNOME Shell extension to draw above windows and to take Tab only while a suggestion shows. Run `pith --install-gnome-extension` to copy it into ~/.local/share/gnome-shell/extensions and add it to enabled-extensions, then log out and back in once and start Pith again. If this does not work, tell us at {ISSUES}/133."
    )
}

impl Gnome {
    pub fn start() -> Option<Self> {
        let connection = owned_connection().or_else(|| {
            log("gnome shell: this process does not own org.pith.Pith, so the extension will refuse its calls");
            match block_on(within(STARTUP_DEADLINE, Connection::session())) {
                Some(Ok(connection)) => Some(connection),
                Some(Err(error)) => {
                    log(&format!("gnome shell: {error}"));
                    None
                }
                None => {
                    log("gnome shell: no answer");
                    None
                }
            }
        })?;
        Some(Self {
            link: Arc::new(Link { connection }),
        })
    }
}

impl Compositor for Gnome {
    fn bind(&self, id: i32, chord: &Chord) -> bool {
        let Some(accelerator) = accelerator(chord) else {
            return false;
        };
        let reply = self.link.call("Grab", &(accelerator.as_str(), id));
        match reply.and_then(|reply| reply.body().deserialize::<bool>().map_err(Fault::of)) {
            Ok(grabbed) => grabbed,
            Err(error) => {
                log(&format!("gnome shell grab: {error}"));
                false
            }
        }
    }

    fn unbind(&self, id: i32, _: &Chord) {
        if let Err(error) = self.link.call("Ungrab", &(id,)) {
            log(&format!("gnome shell ungrab: {error}"));
        }
    }

    fn focused(&self) -> Option<Rect> {
        let reply = self.link.call("Focused", &()).ok()?;
        let (x, y, width, height): (i32, i32, i32, i32) = reply.body().deserialize().ok()?;
        (width > 0 && height > 0).then_some(Rect {
            x,
            y,
            width,
            height,
        })
    }

    fn canvas(&self) -> Option<Box<dyn Canvas>> {
        Some(Box::new(Screen {
            link: self.link.clone(),
            shown: false,
        }))
    }

    fn keystrokes(&self) -> Option<Arc<dyn Keystrokes>> {
        Some(Arc::new(Typed {
            link: self.link.clone(),
        }))
    }
}

impl Canvas for Screen {
    fn has_alpha(&self) -> bool {
        true
    }

    fn visible(&self) -> bool {
        self.shown
    }

    fn present(&mut self, at: Point, size: Size, pixels: &[u32]) -> Result<(), Fault> {
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|pixel| pixel.to_ne_bytes())
            .collect();
        self.link
            .call("Show", &(at.x, at.y, size.width, size.height, bytes))?;
        self.shown = true;
        Ok(())
    }

    fn hide(&mut self) -> Result<(), Fault> {
        if !self.shown {
            return Ok(());
        }
        self.shown = false;
        self.link.call("Hide", &()).map(|_| ())
    }
}

impl Keystrokes for Typed {
    fn press(&self, chord: &Chord) -> Result<(), Fault> {
        let key = keysym(chord.key).ok_or_else(|| Fault::new("that key has no name"))?;
        self.link
            .call("Press", &(key.as_str(), held(chord, KEY_MODIFIERS)))
            .map(|_| ())
    }
}
