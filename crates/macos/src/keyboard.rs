use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
use pith_core::{Chord, Key};
use pith_shell::Layout;
use pith_shell::macos::MacLayout;

use crate::main_thread::later;

const KEY_CODE_COUNT: u16 = 128;
const DISPLAY_ACTION: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;
const NO_MODIFIERS: u32 = 0;
const UNITS: usize = 4;
const WAIT: Duration = Duration::from_millis(500);

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentASCIICapableKeyboardInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: *mut CFType, key: &CFString) -> *const CFData;
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn UCKeyTranslate(
        layout: *const u8,
        key_code: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_keys: *mut u32,
        capacity: usize,
        length: *mut usize,
        units: *mut u16,
    ) -> i32;
}

fn shown(layout: *const u8, keyboard: u32, key_code: u16) -> Option<char> {
    let mut dead_keys = 0u32;
    let mut length = 0usize;
    let mut units = [0u16; UNITS];
    let status = unsafe {
        UCKeyTranslate(
            layout,
            key_code,
            DISPLAY_ACTION,
            NO_MODIFIERS,
            keyboard,
            NO_DEAD_KEYS,
            &mut dead_keys,
            UNITS,
            &mut length,
            units.as_mut_ptr(),
        )
    };
    if status != 0 || length != 1 {
        return None;
    }
    char::from_u32(u32::from(units[0])).map(|c| c.to_ascii_lowercase())
}

fn lookup(wanted: char) -> Option<u32> {
    let source = NonNull::new(unsafe { TISCopyCurrentASCIICapableKeyboardInputSource() })?;
    let source = unsafe { CFRetained::from_raw(source) };
    let data = unsafe {
        TISGetInputSourceProperty(
            CFRetained::as_ptr(&source).as_ptr(),
            kTISPropertyUnicodeKeyLayoutData,
        )
    };
    let layout = unsafe { data.as_ref() }?.byte_ptr();
    let events = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    let keyboard = CGEventSource::keyboard_type(events.as_deref());
    (0..KEY_CODE_COUNT)
        .find(|code| shown(layout, keyboard, *code) == Some(wanted))
        .map(u32::from)
}

pub(crate) fn typed_key(wanted: char) -> Option<u32> {
    if MainThreadMarker::new().is_some() {
        return lookup(wanted);
    }
    let (sender, receiver) = mpsc::channel();
    later(move |_| {
        let _ = sender.send(lookup(wanted));
    });
    receiver.recv_timeout(WAIT).ok().flatten()
}

#[derive(Clone, Copy, Default)]
pub(crate) struct SystemLayout;

impl Layout for SystemLayout {
    fn keycode(&self, key: Key) -> Option<u32> {
        match key {
            Key::Char(c) if c.is_ascii_alphabetic() => {
                typed_key(c.to_ascii_lowercase()).or_else(|| MacLayout.keycode(key))
            }
            _ => MacLayout.keycode(key),
        }
    }

    fn mask(&self, chord: &Chord) -> Option<u32> {
        MacLayout.mask(chord)
    }

    fn chord_bits(&self) -> u32 {
        MacLayout.chord_bits()
    }
}
