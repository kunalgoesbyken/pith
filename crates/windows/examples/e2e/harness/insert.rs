use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pith_windows::{Inbound, Inbox, Trigger, paste, paste_reporting};
use windows::Win32::UI::Controls::EM_REPLACESEL;

use crate::common::wide;
use crate::harness::edit::send;

pub(crate) static TARGET: AtomicIsize = AtomicIsize::new(0);
pub(crate) static THROUGH_CLIPBOARD: AtomicBool = AtomicBool::new(false);
pub(crate) static REAL_PASTE: AtomicBool = AtomicBool::new(false);
pub(crate) static IGNORE_INSERTS: AtomicBool = AtomicBool::new(false);
static FAIL_NEXT_INSERT: AtomicBool = AtomicBool::new(false);
static DROPS_GO_TO: OnceLock<Inbox> = OnceLock::new();

pub(crate) fn report_drops_to(inbox: Inbox) {
    let _ = DROPS_GO_TO.set(inbox);
}

pub(crate) fn fail_next_insert() {
    FAIL_NEXT_INSERT.store(true, Ordering::SeqCst);
}

pub(crate) fn insert_now(text: String) {
    if FAIL_NEXT_INSERT.swap(false, Ordering::SeqCst) {
        if let Some(inbox) = DROPS_GO_TO.get() {
            inbox.post(Inbound::InsertFailed);
        }
        return;
    }
    if IGNORE_INSERTS.load(Ordering::SeqCst) {
        return;
    }
    if REAL_PASTE.load(Ordering::SeqCst) {
        let inbox = DROPS_GO_TO.get().cloned();
        paste_reporting(text, Trigger::Chord, move || {
            if let Some(inbox) = &inbox {
                inbox.post(Inbound::InsertFailed);
            }
        });
        return;
    }
    let hwnd = TARGET.load(Ordering::SeqCst);
    if THROUGH_CLIPBOARD.load(Ordering::SeqCst) {
        paste(text, Trigger::Message(hwnd));
    } else {
        replace_selection(hwnd, &text);
    }
}

fn replace_selection(edit: isize, text: &str) {
    let text = wide(text);
    send(edit, EM_REPLACESEL, 1, text.as_ptr() as isize);
}

pub(crate) fn insert_after(text: String, lag: Duration) {
    static QUEUE: OnceLock<Mutex<Sender<(isize, String, Instant)>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, receiver) = channel::<(isize, String, Instant)>();
        std::thread::spawn(move || {
            while let Ok((hwnd, text, due)) = receiver.recv() {
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                replace_selection(hwnd, &text);
            }
        });
        Mutex::new(sender)
    });
    if let Ok(sender) = queue.lock() {
        let _ = sender.send((TARGET.load(Ordering::SeqCst), text, Instant::now() + lag));
    }
}
