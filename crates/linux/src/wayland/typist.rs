use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use pith_core::Chord;
use pith_shell::Fault;
use rustix::fs::{MemfdFlags, memfd_create};

use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;

use super::compositor::keysym;
use super::keys::Keystrokes;
use super::wire::Wire;

const XKB_V1: u32 = 1;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;
const KEY_CODE: u32 = 1;
const CONTROL_CODE: u32 = 2;
const SHIFT_CODE: u32 = 3;
const ALT_CODE: u32 = 4;
const SUPER_CODE: u32 = 5;

pub struct Typist {
    wire: Arc<Wire>,
    manager: ZwpVirtualKeyboardManagerV1,
}

fn keymap(sym: &str) -> String {
    format!(
        "xkb_keymap {{
xkb_keycodes \"pith\" {{ minimum = 8; maximum = 255; <PKEY> = 9; <PCTL> = 10; <PSFT> = 11; <PALT> = 12; <PSUP> = 13; }};
xkb_types \"pith\" {{ include \"complete\" }};
xkb_compat \"pith\" {{ include \"complete\" }};
xkb_symbols \"pith\" {{
key <PKEY> {{ [ {sym} ] }};
key <PCTL> {{ [ Control_L ] }};
key <PSFT> {{ [ Shift_L ] }};
key <PALT> {{ [ Alt_L ] }};
key <PSUP> {{ [ Super_L ] }};
modifier_map Control {{ <PCTL> }};
modifier_map Shift {{ <PSFT> }};
modifier_map Mod1 {{ <PALT> }};
modifier_map Mod4 {{ <PSUP> }};
}};
}};
\0"
    )
}

fn clock() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u32)
}

impl Typist {
    pub fn new(wire: &Arc<Wire>) -> Option<Self> {
        Some(Self {
            wire: wire.clone(),
            manager: wire.keyboards.clone()?,
        })
    }
}

impl Keystrokes for Typist {
    fn press(&self, chord: &Chord) -> Result<(), Fault> {
        let sym = keysym(chord.key).ok_or_else(|| Fault::new("that key has no name"))?;
        let text = keymap(&sym);
        let file = File::from(memfd_create("pith-keymap", MemfdFlags::CLOEXEC).map_err(Fault::of)?);
        file.write_all_at(text.as_bytes(), 0).map_err(Fault::of)?;
        let size = u32::try_from(text.len()).map_err(Fault::of)?;
        let wire = &self.wire;
        let keyboard = self
            .manager
            .create_virtual_keyboard(&wire.seat, &wire.qh, ());
        keyboard.keymap(XKB_V1, file.as_fd(), size);
        let held: Vec<u32> = [
            (chord.ctrl, CONTROL_CODE),
            (chord.shift, SHIFT_CODE),
            (chord.alt, ALT_CODE),
            (chord.win, SUPER_CODE),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, code)| code)
        .collect();
        for code in &held {
            keyboard.key(clock(), *code, PRESSED);
        }
        keyboard.key(clock(), KEY_CODE, PRESSED);
        keyboard.key(clock(), KEY_CODE, RELEASED);
        for code in held.iter().rev() {
            keyboard.key(clock(), *code, RELEASED);
        }
        keyboard.destroy();
        wire.connection.flush().map_err(Fault::of)
    }
}
