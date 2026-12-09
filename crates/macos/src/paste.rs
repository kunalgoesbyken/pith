use std::time::Duration;

use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSArray, NSString};
use pith_core::{Chord, Key, log};
use pith_shell::mac::MacLayout;
use pith_shell::{Layout, PasteTarget, Paster, Target};

use crate::events::press;

const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";
const RESTORE_AFTER: Duration = Duration::from_millis(300);

pub(crate) struct MacPaster;

fn take_previous(board: &NSPasteboard) -> Option<Retained<NSString>> {
    board.stringForType(unsafe { NSPasteboardTypeString })
}

fn put(board: &NSPasteboard, text: &NSString, transient: bool) {
    let plain = unsafe { NSPasteboardTypeString };
    let marker = NSString::from_str(TRANSIENT_TYPE);
    let types = if transient {
        NSArray::from_slice(&[plain, &*marker])
    } else {
        NSArray::from_slice(&[plain])
    };
    unsafe { board.declareTypes_owner(&types, None) };
    board.setString_forType(text, plain);
    if transient {
        board.setString_forType(&NSString::from_str(""), &marker);
    }
}

fn paste_chord() -> Option<(u32, u64)> {
    let chord = Chord {
        win: true,
        ..Chord::plain(Key::Char('v'))
    };
    Some((
        MacLayout.keycode(chord.key)?,
        u64::from(MacLayout.mask(&chord)?),
    ))
}

impl Paster for MacPaster {
    fn focus(&self) -> Option<PasteTarget> {
        Some(PasteTarget(0))
    }

    fn paste(&self, text: String, _focus: PasteTarget, _target: Target) {
        std::thread::spawn(move || {
            let Some((keycode, flags)) = paste_chord() else {
                log("paste needs a V key");
                return;
            };
            let board = NSPasteboard::generalPasteboard();
            let previous = take_previous(&board);
            put(&board, &NSString::from_str(&text), true);
            if let Err(error) = press(keycode, flags) {
                log(&format!("paste not sent: {error}"));
            }
            std::thread::sleep(RESTORE_AFTER);
            if let Some(previous) = previous {
                put(&board, &previous, false);
            }
        });
    }

    fn finish(self: Box<Self>) {}
}
