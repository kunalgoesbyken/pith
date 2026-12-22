use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};
use pith_core::{Chord, Key, log};
use pith_shell::{Current, Inbound, Inbox, Layout, PasteTarget, Paster, Target};

use crate::events::press;
use crate::keyboard::SystemLayout;

const TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";
const FOCUS_SETTLE: Duration = Duration::from_millis(150);
const RESTORE_AFTER: Duration = Duration::from_millis(300);

type Saved = Vec<Vec<(Retained<NSString>, Retained<NSData>)>>;

pub(crate) struct MacPaster {
    current: Current,
    inbox: Inbox,
}

impl MacPaster {
    pub(crate) fn new(current: Current, inbox: Inbox) -> Self {
        Self { current, inbox }
    }
}

fn snapshot(board: &NSPasteboard) -> Saved {
    let Some(items) = board.pasteboardItems() else {
        return Vec::new();
    };
    items
        .to_vec()
        .iter()
        .map(|item| {
            item.types()
                .to_vec()
                .into_iter()
                .filter_map(|kind| item.dataForType(&kind).map(|data| (kind, data)))
                .collect::<Vec<_>>()
        })
        .filter(|entries| !entries.is_empty())
        .collect()
}

fn restore(board: &NSPasteboard, saved: &Saved) {
    board.clearContents();
    if saved.is_empty() {
        return;
    }
    let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = saved
        .iter()
        .map(|entries| {
            let item = NSPasteboardItem::new();
            for (kind, data) in entries {
                item.setData_forType(data, kind);
            }
            ProtocolObject::from_retained(item)
        })
        .collect();
    board.writeObjects(&NSArray::from_retained_slice(&items));
}

fn put(board: &NSPasteboard, text: &NSString) {
    let plain = unsafe { NSPasteboardTypeString };
    let marker = NSString::from_str(TRANSIENT_TYPE);
    let types = NSArray::from_slice(&[plain, &*marker]);
    unsafe { board.declareTypes_owner(&types, None) };
    board.setString_forType(text, plain);
    board.setString_forType(&NSString::from_str(""), &marker);
}

fn paste_chord() -> Option<(u32, u64)> {
    let chord = Chord {
        win: true,
        ..Chord::plain(Key::Char('v'))
    };
    Some((
        SystemLayout.keycode(chord.key)?,
        u64::from(SystemLayout.mask(&chord)?),
    ))
}

fn deliver(text: &str, keycode: u32, flags: u64) {
    let board = NSPasteboard::generalPasteboard();
    let previous = snapshot(&board);
    put(&board, &NSString::from_str(text));
    let left = board.changeCount();
    if let Err(error) = press(keycode, flags) {
        log(&format!("paste not sent: {error}"));
    }
    std::thread::sleep(RESTORE_AFTER);
    if board.changeCount() == left {
        restore(&board, &previous);
    }
}

impl Paster for MacPaster {
    fn focus(&self) -> Option<PasteTarget> {
        Some(PasteTarget(0))
    }

    fn paste(&self, text: String, _focus: PasteTarget, target: Target) {
        let current = self.current.clone();
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let Some((keycode, flags)) = paste_chord() else {
                log("paste needs a V key");
                inbox.post(Inbound::Unpasted);
                return;
            };
            std::thread::sleep(FOCUS_SETTLE);
            if current.get().as_ref() != Some(&target) {
                log("the focus moved before the paste, nothing was pasted");
                inbox.post(Inbound::Unpasted);
                return;
            }
            deliver(&text, keycode, flags);
        });
    }

    fn finish(self: Box<Self>) {}
}
