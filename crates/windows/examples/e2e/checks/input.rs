use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use pith_windows::{Trigger, fail_next_offer, paste, paste_reporting};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT, VK_SPACE};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT,
    WTS_SESSION_LOCK,
};
use windows::core::w;

use pith_core::Action;

use crate::harness::actions::{is_hide, is_request};
use crate::harness::clipboard::{
    clipboard_bytes, clipboard_text, empty_while_held, format_present, object_format_present,
    set_clipboard_object, set_clipboard_text, set_clipboard_unrenderable, set_clipboard_with,
};
use crate::harness::edit::{get_text, set_text};
use crate::harness::fixtures::PROSE;
use crate::harness::focus::{chord, focus, hold, release};
use crate::harness::reader::OtherReader;
use crate::harness::rig::Rig;
use crate::harness::window::{
    Field, SUGGEST_CHORDS, delay_paste, spawn_active_window, spawn_key_window,
};

const OLD: &str = "OLD-CLIPBOARD";
const TOO_BIG: usize = 70 << 20;
const SETTLE: Duration = Duration::from_millis(2500);
const FALLBACK: Duration = Duration::from_secs(8);
const SLOW_READ_MS: u64 = 1500;
const OTHER_READS_AFTER_MS: u64 = 400;
const EMPTY_AFTER: Duration = Duration::from_millis(250);
const EMPTY_RETURNS_WITHIN: Duration = Duration::from_millis(150);

fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

fn wait_for_text(edit: isize, wanted: &str, limit: Duration) -> bool {
    wait_until(limit, || get_text(edit) == wanted)
}

fn paste_windows() -> (Field, Field) {
    static WINDOWS: OnceLock<(Field, Field)> = OnceLock::new();
    *WINDOWS.get_or_init(|| {
        (
            spawn_active_window("Pith e2e paste one", 1000, 520),
            spawn_active_window("Pith e2e paste two", 1000, 750),
        )
    })
}

fn dropped() -> (impl Fn() + Send + 'static, Receiver<()>) {
    let (sender, receiver) = channel();
    (
        move || {
            let _ = sender.send(());
        },
        receiver,
    )
}

fn paste_here(text: &str) -> Receiver<()> {
    let (report, failed) = dropped();
    paste_reporting(text.into(), Trigger::Chord, report);
    failed
}

pub(crate) fn paste_follows_focus(rig: &mut Rig) {
    let (one, two) = paste_windows();
    set_text(one.edit, "");
    set_text(two.edit, "");
    let focused = focus(one);
    rig.check(
        "paste setup: the first window has the keyboard",
        focused,
        String::new(),
    );
    set_clipboard_text(OLD);
    let failed = paste_here("INSERTED");
    std::thread::sleep(SETTLE);
    rig.check(
        "a paste with the same window and focus lands once",
        get_text(one.edit) == "INSERTED" && failed.try_recv().is_err(),
        format!("text {:?}", get_text(one.edit)),
    );
    rig.check(
        "the old clipboard is back after the paste",
        clipboard_text().as_deref() == Some(OLD),
        format!("clipboard {:?}", clipboard_text()),
    );

    set_text(one.edit, "");
    set_clipboard_text(OLD);
    hold(VK_CONTROL);
    let failed = paste_here("MISDIRECTED");
    std::thread::sleep(Duration::from_millis(300));
    let moved = focus(two);
    release(VK_CONTROL);
    let abandoned = failed.recv_timeout(Duration::from_secs(5)).is_ok();
    std::thread::sleep(Duration::from_millis(500));
    rig.check(
        "paste setup: the second window took the focus",
        moved,
        String::new(),
    );
    rig.check(
        "a paste is dropped when the window changed while keys were held",
        abandoned
            && get_text(one.edit).is_empty()
            && get_text(two.edit).is_empty()
            && clipboard_text().as_deref() == Some(OLD),
        format!(
            "reported {abandoned}, first {:?}, second {:?}, clipboard {:?}",
            get_text(one.edit),
            get_text(two.edit),
            clipboard_text()
        ),
    );
    release(VK_CONTROL);
}

pub(crate) fn paste_clipboard_care(rig: &mut Rig) {
    let (one, _) = paste_windows();
    let focused = focus(one);
    rig.check(
        "paste setup: the window has the keyboard",
        focused,
        String::new(),
    );

    set_text(one.edit, "");
    set_clipboard_with(OLD, "PithE2ECustom", b"custom bytes");
    delay_paste(one, 1500);
    paste("SLOW-TARGET".into(), Trigger::Chord);
    std::thread::sleep(Duration::from_secs(4));
    rig.check(
        "a slow target gets our text, not the old clipboard",
        get_text(one.edit) == "SLOW-TARGET",
        format!("text {:?}", get_text(one.edit)),
    );
    rig.check(
        "the old clipboard comes back with its extra formats once the target has read ours",
        clipboard_text().as_deref() == Some(OLD)
            && clipboard_bytes("PithE2ECustom").as_deref() == Some(b"custom bytes".as_slice()),
        format!(
            "text {:?}, custom {:?}",
            clipboard_text(),
            clipboard_bytes("PithE2ECustom")
        ),
    );

    delay_paste(one, 0);
    set_text(one.edit, "");
    set_clipboard_text(OLD);
    hold(VK_CONTROL);
    paste("AFTER-COPY".into(), Trigger::Chord);
    std::thread::sleep(Duration::from_millis(300));
    set_clipboard_text("COPIED-BY-USER");
    release(VK_CONTROL);
    std::thread::sleep(SETTLE);
    rig.check(
        "a copy made while the paste waits for the keys is not lost",
        clipboard_text().as_deref() == Some("COPIED-BY-USER") && get_text(one.edit) == "AFTER-COPY",
        format!(
            "clipboard {:?}, text {:?}",
            clipboard_text(),
            get_text(one.edit)
        ),
    );

    set_text(one.edit, "");
    set_clipboard_with(OLD, "PithE2ECustom", b"custom bytes");
    delay_paste(one, SLOW_READ_MS);
    let other = OtherReader::spawn_unrelated(OTHER_READS_AFTER_MS);
    rig.check(
        "paste setup: a second clipboard reader runs in another process",
        other.is_some(),
        String::new(),
    );
    paste("SLOW-AGAIN".into(), Trigger::Chord);
    std::thread::sleep(Duration::from_secs(4));
    let early = clipboard_text();
    rig.check(
        "a clipboard reader other than the target does not start the restore early",
        get_text(one.edit) == "SLOW-AGAIN" && early.as_deref() == Some("SLOW-AGAIN"),
        format!("text {:?}, clipboard {early:?}", get_text(one.edit)),
    );
    std::thread::sleep(FALLBACK);
    rig.check(
        "the old clipboard still comes back once the long wait ends",
        clipboard_text().as_deref() == Some(OLD)
            && clipboard_bytes("PithE2ECustom").as_deref() == Some(b"custom bytes".as_slice()),
        format!(
            "text {:?}, custom {:?}",
            clipboard_text(),
            clipboard_bytes("PithE2ECustom")
        ),
    );
    drop(other);

    delay_paste(one, 0);
    set_text(one.edit, "");
    set_clipboard_text(OLD);
    paste("ONE".into(), Trigger::Chord);
    let first = wait_for_text(one.edit, "ONE", Duration::from_secs(3));
    hold(VK_CONTROL);
    paste("TWO".into(), Trigger::Chord);
    std::thread::sleep(Duration::from_millis(300));
    set_clipboard_text("COPIED-BETWEEN");
    release(VK_CONTROL);
    std::thread::sleep(SETTLE);
    rig.check(
        "a copy made while the second paste of a chain waits is not overwritten",
        first
            && clipboard_text().as_deref() == Some("COPIED-BETWEEN")
            && get_text(one.edit) == "ONETWO",
        format!(
            "first {first}, clipboard {:?}, text {:?}",
            clipboard_text(),
            get_text(one.edit)
        ),
    );

    set_text(one.edit, "");
    set_clipboard_text(OLD);
    delay_paste(one, 0);
    paste("ONE".into(), Trigger::Chord);
    let first = wait_for_text(one.edit, "ONE", Duration::from_secs(3));
    hold(VK_CONTROL);
    paste("TWO".into(), Trigger::Chord);
    std::thread::sleep(Duration::from_millis(150));
    let took = empty_while_held(EMPTY_AFTER, "THEIR-COPY", || release(VK_CONTROL));
    std::thread::sleep(SETTLE);
    rig.check(
        "another program emptying the clipboard while Pith waits to open it is not held up",
        first && took.is_some_and(|took| took < EMPTY_RETURNS_WITHIN),
        format!("first {first}, took {took:?}"),
    );
    rig.check(
        "the clipboard that program wrote is not replaced by the old one",
        clipboard_text().as_deref() == Some("THEIR-COPY") && get_text(one.edit) == "ONE",
        format!(
            "clipboard {:?}, text {:?}",
            clipboard_text(),
            get_text(one.edit)
        ),
    );

    set_text(one.edit, "");
    set_clipboard_with(OLD, "PithE2ECustom", b"custom bytes");
    fail_next_offer();
    let failed = paste_here("REFUSED");
    let reported = failed.recv_timeout(Duration::from_secs(5)).is_ok();
    std::thread::sleep(Duration::from_millis(800));
    rig.check(
        "a paste whose clipboard offer fails gives the old clipboard back",
        reported
            && get_text(one.edit).is_empty()
            && clipboard_text().as_deref() == Some(OLD)
            && clipboard_bytes("PithE2ECustom").as_deref() == Some(b"custom bytes".as_slice()),
        format!(
            "reported {reported}, text {:?}, clipboard {:?}, custom {:?}",
            get_text(one.edit),
            clipboard_text(),
            clipboard_bytes("PithE2ECustom")
        ),
    );

    set_text(one.edit, "");
    let stored = set_clipboard_object();
    println!("[INFO] unsavable clipboard stored: {stored}");
    let (report, failed) = dropped();
    paste_reporting("TYPED-INSTEAD".into(), Trigger::Message(one.edit), report);
    std::thread::sleep(Duration::from_millis(800));
    let abandoned = failed.try_recv().is_ok();
    rig.check(
        "a clipboard Pith cannot save is left alone and the text is typed instead",
        stored && !abandoned && get_text(one.edit) == "TYPED-INSTEAD" && object_format_present(),
        format!(
            "stored {stored}, reported {abandoned}, text {:?}, still there {}",
            get_text(one.edit),
            object_format_present()
        ),
    );

    set_text(one.edit, "");
    let big = vec![0u8; TOO_BIG];
    let stored = set_clipboard_with(OLD, "PithE2EBig", &big);
    let (report, failed) = dropped();
    paste_reporting("BIG-CLIPBOARD".into(), Trigger::Message(one.edit), report);
    std::thread::sleep(SETTLE);
    let abandoned = failed.try_recv().is_ok();
    rig.check(
        "a clipboard over the save limit is typed over, not dropped, and kept whole",
        stored
            && !abandoned
            && get_text(one.edit) == "BIG-CLIPBOARD"
            && clipboard_text().as_deref() == Some(OLD)
            && clipboard_bytes("PithE2EBig").is_some_and(|bytes| bytes.len() == TOO_BIG),
        format!(
            "stored {stored}, reported {abandoned}, text {:?}, clipboard {:?}",
            get_text(one.edit),
            clipboard_text()
        ),
    );
    drop(big);

    set_text(one.edit, "");
    let stored = set_clipboard_unrenderable(one.host, OLD, "PithE2EDelayed");
    let (report, failed) = dropped();
    paste_reporting("FORMAT-KEPT".into(), Trigger::Message(one.edit), report);
    std::thread::sleep(SETTLE);
    let abandoned = failed.try_recv().is_ok();
    rig.check(
        "a clipboard format that cannot be read is never lost: the text is typed and the format stays",
        stored
            && !abandoned
            && get_text(one.edit) == "FORMAT-KEPT"
            && format_present("PithE2EDelayed")
            && clipboard_text().as_deref() == Some(OLD),
        format!(
            "stored {stored}, reported {abandoned}, text {:?}, format there {}, clipboard {:?}",
            get_text(one.edit),
            format_present("PithE2EDelayed"),
            clipboard_text()
        ),
    );

    set_text(one.edit, "");
    let stored = set_clipboard_object();
    let started = std::time::Instant::now();
    let (report, failed) = dropped();
    let (second_report, second_failed) = dropped();
    paste_reporting("ONE".into(), Trigger::Message(one.edit), report);
    paste_reporting("TWO".into(), Trigger::Message(one.edit), second_report);
    let both = wait_for_text(one.edit, "ONETWO", Duration::from_secs(5));
    rig.check(
        "two accepts queued behind an unsaveable clipboard are typed in order without waiting",
        stored
            && both
            && started.elapsed() < Duration::from_secs(3)
            && failed.try_recv().is_err()
            && second_failed.try_recv().is_err()
            && object_format_present(),
        format!(
            "stored {stored}, text {:?}, took {:?}",
            get_text(one.edit),
            started.elapsed()
        ),
    );
}

pub(crate) fn paste_read_by_a_child_process(rig: &mut Rig) {
    let keys = spawn_key_window("Pith e2e child reader", 60, 860);
    let focused = focus(keys);
    rig.check(
        "child reader setup: a window that reads nothing has the keyboard",
        focused,
        String::new(),
    );
    set_clipboard_with(OLD, "PithE2ECustom", b"custom bytes");
    let Some(reader) = OtherReader::spawn_child(OTHER_READS_AFTER_MS) else {
        return rig.check(
            "child reader setup: the reader started",
            false,
            String::new(),
        );
    };
    paste("CHILD-READ".into(), Trigger::Chord);
    let started = std::time::Instant::now();
    let back = wait_until(Duration::from_secs(4), || {
        clipboard_text().as_deref() == Some(OLD)
    });
    rig.check(
        "a clipboard read by a child process of the target counts as the target and the old clipboard returns at once",
        back && clipboard_bytes("PithE2ECustom").as_deref() == Some(b"custom bytes".as_slice()),
        format!("back {back} after {:?}", started.elapsed()),
    );
    drop(reader);
}

pub(crate) fn suggest_chord_reaches_the_app(rig: &mut Rig) {
    let keys = spawn_key_window("Pith e2e keys", 60, 880);
    let focused = focus(keys);
    rig.check(
        "chord setup: the key window has the keyboard",
        focused,
        String::new(),
    );
    let suggest = [VK_CONTROL, VK_SHIFT, VK_SPACE];

    rig.place(rig.locked, "", 0);
    std::thread::sleep(Duration::from_millis(500));
    rig.drain();
    let before = SUGGEST_CHORDS.load(Ordering::SeqCst);
    chord(&suggest);
    let seen = rig.settle(Duration::from_millis(1500));
    let reached = SUGGEST_CHORDS.load(Ordering::SeqCst) - before;
    rig.check(
        "Suggest now with a password field is passed to the app",
        reached == 1 && !seen.iter().any(is_request),
        format!("reached the app {reached} times, seen {seen:?}"),
    );

    rig.fresh(rig.a, "");
    rig.type_slowly(rig.a.edit, "Hello", 10);
    rig.settle(Duration::from_millis(900));
    let before = SUGGEST_CHORDS.load(Ordering::SeqCst);
    chord(&suggest);
    let seen = rig.settle(Duration::from_millis(1500));
    let reached = SUGGEST_CHORDS.load(Ordering::SeqCst) - before;
    rig.check(
        "Suggest now in a usable field asks for a suggestion and keeps the key",
        reached == 0 && seen.iter().any(is_request),
        format!("reached the app {reached} times, seen {seen:?}"),
    );
}

pub(crate) fn post_session_change(reason: u32) {
    let control = unsafe { FindWindowW(w!("PithControl"), None).expect("control window") };
    unsafe {
        PostMessageW(
            Some(control),
            WM_WTSSESSION_CHANGE,
            WPARAM(reason as usize),
            LPARAM(1),
        )
        .expect("post session change");
    }
}

pub(crate) fn session_end_hides_the_overlay(rig: &mut Rig) {
    let field = rig.a;
    for (name, reason) in [
        ("lock", WTS_SESSION_LOCK),
        ("remote disconnect", WTS_REMOTE_DISCONNECT),
        ("console disconnect", WTS_CONSOLE_DISCONNECT),
    ] {
        let Some(_) = rig.suggestion_for(field, &PROSE, 1) else {
            rig.check(&format!("{name} setup"), false, "no suggestion".into());
            continue;
        };
        rig.drain();
        post_session_change(reason);
        let seen = rig.settle(Duration::from_millis(600));
        rig.check(
            &format!("{name} hides the suggestion and lets go of the keys"),
            seen.iter().any(is_hide) && seen.iter().any(|a| matches!(a, Action::DisarmKeys)),
            format!("{seen:?}"),
        );
    }
}
