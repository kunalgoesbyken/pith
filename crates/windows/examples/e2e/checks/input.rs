use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use pith_windows::{Trigger, paste, paste_reporting};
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
    clipboard_bytes, clipboard_text, object_format_present, set_clipboard_object,
    set_clipboard_text, set_clipboard_with,
};
use crate::harness::edit::{get_text, set_text};
use crate::harness::fixtures::PROSE;
use crate::harness::focus::{chord, focus, hold, release};
use crate::harness::rig::Rig;
use crate::harness::window::{
    Field, SUGGEST_CHORDS, delay_paste, spawn_active_window, spawn_key_window,
};

const OLD: &str = "OLD-CLIPBOARD";
const SETTLE: Duration = Duration::from_millis(2500);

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
    let stored = set_clipboard_object();
    println!("[INFO] unsavable clipboard stored: {stored}");
    let (report, failed) = dropped();
    paste_reporting("NOT-PASTED".into(), Trigger::Message(one.edit), report);
    let abandoned = failed.recv_timeout(Duration::from_secs(5)).is_ok();
    println!("[INFO] unsavable paste reported: {abandoned}");
    std::thread::sleep(Duration::from_millis(800));
    rig.check(
        "a clipboard Pith cannot save is left alone, never replaced or emptied",
        stored && abandoned && get_text(one.edit).is_empty() && object_format_present(),
        format!(
            "stored {stored}, reported {abandoned}, text {:?}, still there {}",
            get_text(one.edit),
            object_format_present()
        ),
    );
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

pub(crate) fn session_end_hides_the_overlay(rig: &mut Rig) {
    let field = rig.a;
    let control = unsafe { FindWindowW(w!("PithControl"), None).expect("control window") };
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
        unsafe {
            PostMessageW(
                Some(control),
                WM_WTSSESSION_CHANGE,
                WPARAM(reason as usize),
                LPARAM(1),
            )
            .expect("post session change");
        }
        let seen = rig.settle(Duration::from_millis(600));
        rig.check(
            &format!("{name} hides the suggestion and lets go of the keys"),
            seen.iter().any(is_hide) && seen.iter().any(|a| matches!(a, Action::DisarmKeys)),
            format!("{seen:?}"),
        );
    }
}
