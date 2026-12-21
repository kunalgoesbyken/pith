use pith_core::Key;

pub(crate) const TAB: u32 = 0xff09;
pub(crate) const RIGHT: u32 = 0xff53;
pub(crate) const ESCAPE: u32 = 0xff1b;
pub(crate) const SPACE: u32 = 0x20;
pub(crate) const FUNCTION_1: u32 = 0xffbe;
pub(crate) const CONTROL_LEFT: u32 = 0xffe3;
pub(crate) const SHIFT_LEFT: u32 = 0xffe1;
pub(crate) const ALT: [u32; 2] = [0xffe9, 0xffea];
pub(crate) const SUPER: [u32; 2] = [0xffeb, 0xffec];

pub(crate) fn of(key: Key) -> u32 {
    match key {
        Key::Tab => TAB,
        Key::Right => RIGHT,
        Key::Escape => ESCAPE,
        Key::Space => SPACE,
        Key::Char(c) => c.to_ascii_lowercase() as u32,
        Key::Function(n) => FUNCTION_1 + u32::from(n) - 1,
    }
}
