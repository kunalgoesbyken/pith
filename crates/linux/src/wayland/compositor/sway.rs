use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use pith_core::{Chord, Rect, log};
use serde::Deserialize;
use serde_json::Value;

use super::{Compositor, command, held, keysym};

const SOCKET: &str = "SWAYSOCK";
const MAGIC: &[u8; 6] = b"i3-ipc";
const HEADER_BYTES: usize = 14;
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;
const IO_LIMIT: Duration = Duration::from_millis(500);
const MODIFIERS: [&str; 4] = ["Control", "Shift", "Mod1", "Mod4"];
const UNBIND_TOOL: &str = "swaymsg";

pub struct Sway {
    socket: PathBuf,
}

#[derive(Deserialize)]
struct Outcome {
    success: bool,
}

impl Sway {
    pub fn detect() -> Option<Self> {
        let socket = std::env::var_os(SOCKET).filter(|path| !path.is_empty())?;
        Some(Self {
            socket: PathBuf::from(socket),
        })
    }

    fn exchange(&self, kind: u32, payload: &[u8]) -> std::io::Result<Vec<u8>> {
        let mut stream = UnixStream::connect(&self.socket)?;
        stream.set_read_timeout(Some(IO_LIMIT))?;
        stream.set_write_timeout(Some(IO_LIMIT))?;
        let length = u32::try_from(payload.len()).unwrap_or_default();
        let mut request = Vec::with_capacity(HEADER_BYTES + payload.len());
        request.extend_from_slice(MAGIC);
        request.extend_from_slice(&length.to_ne_bytes());
        request.extend_from_slice(&kind.to_ne_bytes());
        request.extend_from_slice(payload);
        stream.write_all(&request)?;
        let mut header = [0u8; HEADER_BYTES];
        stream.read_exact(&mut header)?;
        let mut size = [0u8; 4];
        size.copy_from_slice(&header[MAGIC.len()..MAGIC.len() + 4]);
        let mut reply = vec![0u8; u32::from_ne_bytes(size) as usize];
        stream.read_exact(&mut reply)?;
        Ok(reply)
    }

    fn run(&self, command: &str) -> bool {
        let reply = match self.exchange(RUN_COMMAND, command.as_bytes()) {
            Ok(reply) => reply,
            Err(error) => {
                log(&format!("sway ipc: {error}"));
                return false;
            }
        };
        serde_json::from_slice::<Vec<Outcome>>(&reply)
            .is_ok_and(|outcomes| outcomes.iter().all(|outcome| outcome.success))
    }
}

fn spelled(chord: &Chord) -> Option<String> {
    let mut parts: Vec<String> = held(chord, MODIFIERS)
        .into_iter()
        .map(str::to_string)
        .collect();
    parts.push(keysym(chord.key)?);
    Some(parts.join("+"))
}

fn focused_node(tree: &Value) -> Option<&Value> {
    let mut pending = vec![tree];
    while let Some(node) = pending.pop() {
        if node.get("focused").and_then(Value::as_bool) == Some(true) {
            return Some(node);
        }
        for key in ["nodes", "floating_nodes"] {
            if let Some(children) = node.get(key).and_then(Value::as_array) {
                pending.extend(children);
            }
        }
    }
    None
}

fn number(node: &Value, key: &str, field: &str) -> Option<i32> {
    i32::try_from(node.get(key)?.get(field)?.as_i64()?).ok()
}

fn content(node: &Value) -> Option<Rect> {
    let rect = Rect {
        x: number(node, "rect", "x")? + number(node, "window_rect", "x")?,
        y: number(node, "rect", "y")? + number(node, "window_rect", "y")?,
        width: number(node, "window_rect", "width")?,
        height: number(node, "window_rect", "height")?,
    };
    (rect.width > 0 && rect.height > 0).then_some(rect)
}

impl Compositor for Sway {
    fn bind(&self, id: i32, chord: &Chord) -> bool {
        let Some(spelled) = spelled(chord) else {
            return false;
        };
        let rescue = format!("{UNBIND_TOOL} unbindsym {spelled}");
        self.run(&format!(
            "bindsym --no-warn {spelled} exec {}",
            command(id, &rescue)
        ))
    }

    fn unbind(&self, _: i32, chord: &Chord) {
        if let Some(spelled) = spelled(chord) {
            self.run(&format!("unbindsym {spelled}"));
        }
    }

    fn focused(&self) -> Option<Rect> {
        let reply = self.exchange(GET_TREE, b"").ok()?;
        let tree: Value = serde_json::from_slice(&reply).ok()?;
        content(focused_node(&tree)?)
    }
}
