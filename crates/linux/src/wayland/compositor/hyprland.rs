use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use pith_core::{Chord, Rect, log};
use serde::Deserialize;

use super::{Compositor, command, held, keysym};

const SIGNATURE: &str = "HYPRLAND_INSTANCE_SIGNATURE";
const RUNTIME: &str = "XDG_RUNTIME_DIR";
const SOCKET: &str = ".socket.sock";
const DIRECTORY: &str = "hypr";
const OK: &str = "ok";
const IO_LIMIT: Duration = Duration::from_millis(500);
const MODIFIERS: [&str; 4] = ["CTRL", "SHIFT", "ALT", "SUPER"];
const UNBIND_TOOL: &str = "hyprctl";

pub struct Hyprland {
    socket: PathBuf,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Window {
    at: [i32; 2],
    size: [i32; 2],
}

impl Hyprland {
    pub fn detect() -> Option<Self> {
        let signature = std::env::var_os(SIGNATURE).filter(|value| !value.is_empty())?;
        let runtime = std::env::var_os(RUNTIME)?;
        Some(Self {
            socket: PathBuf::from(runtime)
                .join(DIRECTORY)
                .join(signature)
                .join(SOCKET),
        })
    }

    fn request(&self, command: &str) -> std::io::Result<String> {
        let mut stream = UnixStream::connect(&self.socket)?;
        stream.set_read_timeout(Some(IO_LIMIT))?;
        stream.set_write_timeout(Some(IO_LIMIT))?;
        stream.write_all(command.as_bytes())?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        Ok(reply)
    }

    fn keyword(&self, command: &str) -> bool {
        match self.request(&format!("/keyword {command}")) {
            Ok(reply) => reply.trim() == OK,
            Err(error) => {
                log(&format!("hyprland ipc: {error}"));
                false
            }
        }
    }
}

fn spelled(chord: &Chord) -> Option<String> {
    Some(format!(
        "{},{}",
        held(chord, MODIFIERS).join(" "),
        keysym(chord.key)?
    ))
}

impl Compositor for Hyprland {
    fn bind(&self, id: i32, chord: &Chord) -> bool {
        let Some(spelled) = spelled(chord) else {
            return false;
        };
        let rescue = format!("{UNBIND_TOOL} keyword unbind '{spelled}'");
        self.keyword(&format!("bind {spelled},exec,{}", command(id, &rescue)))
    }

    fn unbind(&self, _: i32, chord: &Chord) {
        if let Some(spelled) = spelled(chord) {
            self.keyword(&format!("unbind {spelled}"));
        }
    }

    fn focused(&self) -> Option<Rect> {
        let reply = self.request("j/activewindow").ok()?;
        let window: Window = serde_json::from_str(&reply).ok()?;
        let [width, height] = window.size;
        (width > 0 && height > 0).then_some(Rect {
            x: window.at[0],
            y: window.at[1],
            width,
            height,
        })
    }
}
