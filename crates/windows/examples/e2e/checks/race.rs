use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::Duration;

use pith_core::Action;
use pith_windows::KeyAction;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::EM_UNDO;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_CONTROL, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_X, VK_Z,
};

use super::typo::{finish_word, offer_after};
use crate::common::window_rect;
use crate::harness::actions::{inserted, is_request, is_show};
use crate::harness::edit::{get_text, send, send_text};
use crate::harness::fixtures::PROSE;
use crate::harness::focus::{chord, focus, hold, release};
use crate::harness::insert::{IGNORE_INSERTS, REAL_PASTE};
use crate::harness::rig::Rig;
use crate::harness::text::tail;
use crate::harness::window::{
    Field, SHIFTED_PASTES, TABS, delay_paste, forget_sent_messages, sent_messages,
    spawn_active_window, spawn_chat_window, spawn_single_line_window,
};

const SLOW_READ: Duration = Duration::from_millis(300);
const FIX_READS: [(Duration, &[&str]); 2] = [
    (Duration::from_millis(50), &["Honestly, I think the z"]),
    (
        SLOW_READ,
        &["Honestly, I think the z", "Honestly, I think teh z"],
    ),
];
const HELD_FIXES: [&str; 2] = ["Honestly, I think the ", "Honestly, I think teh "];
const GAPS_MS: [u64; 2] = [15, 120];
const HOLD_SETTLE_MS: u64 = 80;
const KEYS_READY: Duration = Duration::from_millis(500);
const HELD_REPEATS: usize = 4;
const LONG_PASTE_MS: u64 = 1500;
const LETTER_GAP_MS: u64 = 90;
const ORDERED_LETTERS: &str = "ABCDEFGHIJKLMNOP";
const SETTLE: Duration = Duration::from_millis(2500);
const SHOWN_WAIT: Duration = Duration::from_secs(10);
const SINGLE_LINE_TEXT: &str = "Quarterly planning notes for the offsite dinner";
const EDGE_SLACK: i32 = 3;
const INSET_SLACK: i32 = 40;

struct Windows {
    prose: Field,
    chat: Field,
    single: Field,
}

fn windows() -> &'static Windows {
    static WINDOWS: OnceLock<Windows> = OnceLock::new();
    WINDOWS.get_or_init(|| Windows {
        prose: spawn_active_window("Pith e2e race", 1000, 520),
        chat: spawn_chat_window("Pith e2e chat", 1000, 750),
        single: spawn_single_line_window("Pith e2e single line", 1000, 290),
    })
}

fn accepted_once(seen: &[Action]) -> String {
    match inserted(seen).as_slice() {
        [text] => text.clone(),
        _ => String::new(),
    }
}

fn pending_suggestion(rig: &mut Rig, field: Field, name: &str) -> Option<(String, String)> {
    rig.faults.slow_reads(Duration::ZERO);
    let Some((_, suggestion)) = rig.suggestion_for(field, &PROSE, 1) else {
        rig.check(&format!("{name}: setup"), false, "no suggestion".into());
        return None;
    };
    rig.faults.slow_reads(SLOW_READ);
    std::thread::sleep(Duration::from_millis(1500));
    rig.drain();
    Some((get_text(field.edit), suggestion))
}

fn shift_released_during_the_wait(rig: &mut Rig, field: Field) {
    let Some((base, suggestion)) = pending_suggestion(rig, field, "race (Shift+Tab)") else {
        return;
    };
    delay_paste(field, 1);
    SHIFTED_PASTES.store(0, Ordering::SeqCst);
    hold(VK_SHIFT);
    chord(&[VK_TAB]);
    std::thread::sleep(Duration::from_millis(HOLD_SETTLE_MS));
    release(VK_SHIFT);
    let seen = rig.settle(SETTLE);
    let text = get_text(field.edit);
    let accepted = accepted_once(&seen);
    let shifted = SHIFTED_PASTES.load(Ordering::SeqCst);
    delay_paste(field, 0);
    rig.check(
        "race: Shift released while the accept waits still pastes with Ctrl alone",
        !accepted.is_empty() && shifted == 0 && text == format!("{base}{accepted}"),
        format!(
            "suggestion {suggestion:?}, accepted {accepted:?}, shifted pastes {shifted}, tail {:?}",
            tail(&text)
        ),
    );
}

fn held_tab_is_not_replayed(rig: &mut Rig, field: Field) {
    let Some((base, suggestion)) = pending_suggestion(rig, field, "race (held Tab)") else {
        return;
    };
    let tabs = TABS.load(Ordering::SeqCst);
    hold(VK_TAB);
    for _ in 0..HELD_REPEATS {
        std::thread::sleep(Duration::from_millis(HOLD_SETTLE_MS / 2));
        hold(VK_TAB);
    }
    release(VK_TAB);
    let seen = rig.settle(SETTLE);
    let text = get_text(field.edit);
    let accepted = accepted_once(&seen);
    let reached = TABS.load(Ordering::SeqCst) - tabs;
    rig.check(
        "race: the auto-repeat of a held Tab is not given back as Tabs",
        !accepted.is_empty() && reached == 0 && text == format!("{base}{accepted}"),
        format!(
            "suggestion {suggestion:?}, accepted {accepted:?}, tabs reached {reached}, tail {:?}",
            tail(&text)
        ),
    );
}

fn typing_across_the_hold_limit_stays_in_order(rig: &mut Rig, field: Field) {
    let Some((_, suggestion)) = pending_suggestion(rig, field, "race (hold limit)") else {
        return;
    };
    delay_paste(field, LONG_PASTE_MS);
    chord(&[VK_TAB]);
    for letter in ORDERED_LETTERS.bytes() {
        std::thread::sleep(Duration::from_millis(LETTER_GAP_MS));
        chord(&[VIRTUAL_KEY(u16::from(letter))]);
    }
    rig.settle(SETTLE);
    let text = get_text(field.edit);
    delay_paste(field, 0);
    rig.check(
        "race: letters typed across the hold limit arrive in the order typed",
        text.ends_with(&ORDERED_LETTERS.to_lowercase()),
        format!("suggestion {suggestion:?}, tail {:?}", tail(&text)),
    );
}

pub(crate) fn keys_keep_their_order_around_an_accept(rig: &mut Rig) {
    let Windows { prose, chat, .. } = windows();
    let (prose, chat) = (*prose, *chat);
    REAL_PASTE.store(true, Ordering::SeqCst);
    rig.faults.slow_reads(Duration::ZERO);
    rig.check(
        "race setup: the test window has the keyboard",
        focus(prose),
        String::new(),
    );
    for gap in GAPS_MS {
        rig.faults.slow_reads(Duration::ZERO);
        let Some((_, suggestion)) = rig.suggestion_for(prose, &PROSE, 1) else {
            rig.check(
                &format!("race ({gap} ms): setup"),
                false,
                "no suggestion".into(),
            );
            continue;
        };
        rig.faults.slow_reads(SLOW_READ);
        std::thread::sleep(Duration::from_millis(1500));
        rig.drain();
        let base = get_text(prose.edit);
        chord(&[VK_TAB]);
        std::thread::sleep(Duration::from_millis(gap));
        chord(&[VK_X]);
        let seen = rig.settle(SETTLE);
        let text = get_text(prose.edit);
        let accepted = accepted_once(&seen);
        rig.check(
            &format!(
                "race ({gap} ms): a letter typed right after Tab lands after the accepted text"
            ),
            !accepted.is_empty() && text == format!("{base}{accepted}x"),
            format!(
                "suggestion {suggestion:?}, accepted {accepted:?}, tail {:?}",
                tail(&text)
            ),
        );
    }
    shift_released_during_the_wait(rig, prose);
    held_tab_is_not_replayed(rig, prose);
    typing_across_the_hold_limit_stays_in_order(rig, prose);

    rig.faults.slow_reads(Duration::ZERO);
    rig.check(
        "race setup: the chat window has the keyboard",
        focus(chat),
        String::new(),
    );
    forget_sent_messages();
    if let Some((_, suggestion)) = rig.suggestion_for(chat, &PROSE, 1) {
        rig.faults.slow_reads(SLOW_READ);
        std::thread::sleep(Duration::from_millis(1500));
        rig.drain();
        let base = get_text(chat.edit);
        chord(&[VK_TAB]);
        std::thread::sleep(Duration::from_millis(GAPS_MS[0]));
        chord(&[VK_RETURN]);
        let seen = rig.settle(SETTLE);
        let accepted = accepted_once(&seen);
        let sent = sent_messages();
        rig.check(
            "race: Tab then Enter sends the whole message and leaves nothing behind",
            !accepted.is_empty()
                && sent == [format!("{base}{accepted}")]
                && get_text(chat.edit).is_empty(),
            format!(
                "suggestion {suggestion:?}, sent {sent:?}, left {:?}",
                get_text(chat.edit)
            ),
        );
    } else {
        rig.check("race (chat): setup", false, "no suggestion".into());
    }
    rig.faults.slow_reads(Duration::ZERO);
    REAL_PASTE.store(false, Ordering::SeqCst);
}

pub(crate) fn a_pending_fix_keeps_the_typed_word(rig: &mut Rig) {
    let field = windows().prose;
    REAL_PASTE.store(true, Ordering::SeqCst);
    rig.faults.slow_reads(Duration::ZERO);
    rig.check(
        "fix setup: the test window has the keyboard",
        focus(field),
        String::new(),
    );
    for (delay, kept) in FIX_READS {
        finish_word(rig, field, "Honestly, I think teh");
        let offered = offer_after(rig, field);
        rig.check(
            &format!("fix setup ({delay:?} reads): the misspelled word is offered its correction"),
            offered.is_some(),
            format!("{offered:?}"),
        );
        rig.settle(KEYS_READY);
        rig.faults.slow_reads(delay);
        rig.drain();
        chord(&[VK_TAB]);
        std::thread::sleep(Duration::from_millis(GAPS_MS[0]));
        chord(&[VK_Z]);
        rig.settle(SETTLE);
        let text = get_text(field.edit);
        rig.check(
            &format!("fix ({delay:?} reads): a letter typed right after Tab loses no word"),
            kept.contains(&text.as_str()),
            format!("text {text:?}"),
        );
        rig.faults.slow_reads(Duration::ZERO);
    }
    finish_word(rig, field, "Honestly, I think teh");
    let offered = offer_after(rig, field);
    rig.check(
        "fix setup (held Tab): the misspelled word is offered its correction",
        offered.is_some(),
        format!("{offered:?}"),
    );
    rig.settle(KEYS_READY);
    rig.faults.slow_reads(SLOW_READ);
    rig.drain();
    hold(VK_TAB);
    for _ in 0..HELD_REPEATS {
        std::thread::sleep(Duration::from_millis(HOLD_SETTLE_MS / 2));
        hold(VK_TAB);
    }
    release(VK_TAB);
    rig.settle(SETTLE);
    let text = get_text(field.edit);
    rig.check(
        "fix (held Tab): the auto-repeat of the accept key adds no Tab to the text",
        HELD_FIXES.contains(&text.as_str()),
        format!("text {text:?}"),
    );
    rig.faults.slow_reads(Duration::ZERO);
    REAL_PASTE.store(false, Ordering::SeqCst);
}

fn press_and_watch(rig: &Rig, keys: &[VIRTUAL_KEY]) -> (usize, Vec<Action>) {
    rig.drain();
    let before = TABS.load(Ordering::SeqCst);
    chord(keys);
    let seen = rig.settle(Duration::from_millis(1500));
    (TABS.load(Ordering::SeqCst) - before, seen)
}

pub(crate) fn tab_stays_with_single_line_fields(rig: &mut Rig) {
    let Windows { prose, single, .. } = windows();
    let (prose, single) = (*prose, *single);
    rig.check(
        "tab owner setup: the single-line window has the keyboard",
        focus(single),
        String::new(),
    );
    let Some(_) = rig.suggestion_for(single, &PROSE, 1) else {
        return rig.check("tab owner: setup", false, "no suggestion".into());
    };
    let base = get_text(single.edit);
    for (name, pressed) in [("Tab", vec![VK_TAB]), ("Shift+Tab", vec![VK_SHIFT, VK_TAB])] {
        let (reached, seen) = press_and_watch(rig, &pressed);
        rig.check(
            &format!(
                "tab owner: {name} in a single-line field reaches the app and inserts nothing"
            ),
            reached == 1 && inserted(&seen).is_empty() && get_text(single.edit) == base,
            format!("reached {reached}, inserts {:?}", inserted(&seen)),
        );
    }
    let (reached, seen) = press_and_watch(rig, &[VK_CONTROL, VK_RIGHT]);
    rig.check(
        "tab owner: Ctrl+Right accepts in a single-line field",
        reached == 0 && !inserted(&seen).is_empty() && get_text(single.edit).len() > base.len(),
        format!("reached {reached}, inserts {:?}", inserted(&seen)),
    );

    rig.check(
        "tab owner setup: the multi-line window has the keyboard",
        focus(prose),
        String::new(),
    );
    let Some(_) = rig.suggestion_for(prose, &PROSE, 1) else {
        return rig.check(
            "tab owner (multi-line): setup",
            false,
            "no suggestion".into(),
        );
    };
    let (reached, seen) = press_and_watch(rig, &[VK_TAB]);
    rig.check(
        "tab owner: Tab in a multi-line field still accepts",
        reached == 0 && !inserted(&seen).is_empty(),
        format!("reached {reached}, inserts {:?}", inserted(&seen)),
    );
}

pub(crate) fn tab_ownership_follows_the_control(rig: &mut Rig) {
    let Windows { chat, single, .. } = windows();
    let (chat, single) = (*chat, *single);
    let cases = [
        ("single-line edit", rig.secret, true),
        ("single-line edit in a window of its own", single, true),
        ("multi-line edit", rig.a, false),
        ("multi-line edit in a form", rig.form, false),
        ("multi-line edit one line high", chat, false),
    ];
    for (name, field, single_line) in cases {
        rig.place(
            field,
            SINGLE_LINE_TEXT,
            SINGLE_LINE_TEXT.encode_utf16().count(),
        );
        std::thread::sleep(Duration::from_millis(350));
        let Some(snapshot) = rig.read(field) else {
            rig.check(
                &format!("shape ({name}): read"),
                false,
                "no snapshot".into(),
            );
            continue;
        };
        rig.check(
            &format!(
                "shape ({name}): Tab {} the form",
                if single_line {
                    "belongs to"
                } else {
                    "stays with"
                }
            ),
            snapshot.tab_moves_on == single_line,
            format!("tab_moves_on {}", snapshot.tab_moves_on),
        );
        let frame = window_rect(HWND(field.edit as _));
        let fits = snapshot.bounds.is_some_and(|bounds| {
            bounds.x >= frame.left - EDGE_SLACK
                && bounds.x <= frame.left + INSET_SLACK
                && bounds.x + bounds.width <= frame.right + EDGE_SLACK
                && bounds.x + bounds.width >= frame.right - INSET_SLACK
                && (bounds.y - frame.top).abs() <= EDGE_SLACK
                && (bounds.height - (frame.bottom - frame.top)).abs() <= EDGE_SLACK
        });
        rig.check(
            &format!("shape ({name}): the suggestion's room is the text box"),
            fits,
            format!("bounds {:?}, window {frame:?}", snapshot.bounds),
        );
    }
}

pub(crate) fn undo_does_not_bring_the_suggestion_back(rig: &mut Rig) {
    let field = rig.a;
    let Some(_) = rig.suggestion_for(field, &PROSE, 1) else {
        return rig.check("undo: setup", false, "no suggestion".into());
    };
    let base = get_text(field.edit);
    rig.key(KeyAction::Accept);
    rig.settle(Duration::from_millis(1200));
    rig.check(
        "undo: the accept landed",
        get_text(field.edit).len() > base.len(),
        format!("tail {:?}", tail(&get_text(field.edit))),
    );
    rig.drain();
    send(field.edit, EM_UNDO, 0, 0);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "undo: the same suggestion is not asked for again",
        get_text(field.edit) == base && !seen.iter().any(is_request) && !seen.iter().any(is_show),
        format!("seen {seen:?}"),
    );
    send_text(field.edit, " ");
    let resumed = rig.wait_show(SHOWN_WAIT);
    rig.check(
        "undo: the next edit brings suggestions back",
        resumed.is_some(),
        format!("{resumed:?}"),
    );
}

pub(crate) fn ignored_accept_is_noticed_once(rig: &mut Rig) {
    let field = rig.a;
    IGNORE_INSERTS.store(true, Ordering::SeqCst);
    for (round, notices_expected) in [(1, 1), (2, 0)] {
        let Some(_) = rig.suggestion_for(field, &PROSE, 1) else {
            rig.check(
                &format!("ignored accept {round}: setup"),
                false,
                "no suggestion".into(),
            );
            continue;
        };
        let base = get_text(field.edit);
        rig.key(KeyAction::Accept);
        let seen = rig.settle(Duration::from_millis(2600));
        let notices = seen
            .iter()
            .filter(|action| matches!(action, Action::AcceptIgnored(_)))
            .count();
        rig.check(
            &format!("ignored accept {round}: the app took nothing and Pith tells you {notices_expected} time(s)"),
            get_text(field.edit) == base && notices == notices_expected,
            format!("notices {notices}, seen {seen:?}"),
        );
        rig.check(
            &format!("ignored accept {round}: suggestions go on afterwards"),
            seen.iter().any(is_request),
            format!("{seen:?}"),
        );
    }
    IGNORE_INSERTS.store(false, Ordering::SeqCst);
}
