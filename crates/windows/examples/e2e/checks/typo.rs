use std::sync::atomic::Ordering;
use std::time::Duration;

use pith_core::{Action, Correction};
use pith_windows::KeyAction;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{EM_SETSEL, EM_UNDO};

use crate::common::{screenshot, window_rect};
use crate::harness::actions::{is_hide, is_request, is_show, requests};
use crate::harness::edit::{get_text, select_range, send, send_text, text_length};
use crate::harness::insert::THROUGH_CLIPBOARD;
use crate::harness::rig::Rig;
use crate::harness::text::tail;
use crate::harness::window::Field;

const KEY_GAP_MS: u64 = 25;
const SNAPSHOT_GAP: Duration = Duration::from_millis(70);
const BOUNDARY: &str = " ";

fn offered(seen: &[Action]) -> Option<&Correction> {
    seen.iter().find_map(|action| match action {
        Action::Offer { correction, .. } => Some(correction),
        _ => None,
    })
}

fn replaced(seen: &[Action]) -> Option<&Correction> {
    seen.iter().find_map(|action| match action {
        Action::Replace { correction, .. } => Some(correction),
        _ => None,
    })
}

fn is_offer(action: &Action) -> bool {
    matches!(action, Action::Offer { .. })
}

fn finish_word(rig: &Rig, field: Field, text: &str) {
    rig.fresh(field, "");
    rig.type_slowly(field.edit, text, KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
}

fn wait_for_offer(rig: &Rig) -> Option<Correction> {
    let (action, _) = rig.wait_for(Duration::from_secs(5), is_offer)?;
    match action {
        Action::Offer { correction, .. } => Some(correction),
        _ => None,
    }
}

pub(crate) fn offer_and_apply(rig: &mut Rig) {
    let field = rig.a;
    for (mode, through_clipboard) in [("selection insert", false), ("clipboard paste", true)] {
        THROUGH_CLIPBOARD.store(through_clipboard, Ordering::SeqCst);
        finish_word(rig, field, "Honestly, I think teh");
        let offer = wait_for_offer(rig);
        rig.check(
            &format!("typo ({mode}): a misspelled word is offered its correction"),
            offer.as_ref().is_some_and(|c| {
                c.word == "teh" && c.replacement == "the" && c.boundary == BOUNDARY
            }),
            format!("{offer:?}"),
        );
        let seen = rig.settle(Duration::from_millis(800));
        rig.check(
            &format!("typo ({mode}): the completion waits while the correction shows"),
            !seen.iter().any(is_request) && !seen.iter().any(is_show),
            format!("{seen:?}"),
        );
        if !through_clipboard {
            screenshot(
                window_rect(HWND(field.host as _)),
                &rig.out_dir.join("e2e-typo.png"),
            );
        }
        let before = get_text(field.edit);
        rig.key(KeyAction::Accept);
        let seen = rig.settle(Duration::from_millis(1500));
        let text = get_text(field.edit);
        rig.check(
            &format!("typo ({mode}): accept replaces exactly the word and keeps the boundary"),
            replaced(&seen).is_some_and(|c| c.word == "teh")
                && text == "Honestly, I think the "
                && before == "Honestly, I think teh ",
            format!("before {before:?}, after {text:?}"),
        );
        let snapshot = rig.read(field);
        rig.check(
            &format!("typo ({mode}): the caret ends after the boundary with nothing selected"),
            snapshot
                .as_ref()
                .is_some_and(|s| s.before == "Honestly, I think the " && !s.has_selection),
            format!("{:?}", snapshot.map(|s| (s.before, s.has_selection))),
        );
        rig.check(
            &format!("typo ({mode}): the correction hides"),
            seen.iter().any(is_hide),
            format!("{seen:?}"),
        );
        rig.check(
            &format!("typo ({mode}): completions resume after the fix"),
            requests(&seen)
                .first()
                .is_some_and(|request| request.prompt.ends_with("Honestly, I think the")),
            format!("{:?}", requests(&seen)),
        );
        let undone = send(field.edit, EM_UNDO, 0, 0) != 0;
        let after_undo = get_text(field.edit);
        rig.check(
            &format!("typo ({mode}): one undo restores the typo"),
            undone && after_undo == before,
            format!("undone {undone}, after {:?}", tail(&after_undo)),
        );
    }
    THROUGH_CLIPBOARD.store(false, Ordering::SeqCst);
    finish_word(rig, field, "Teh");
    let offer = wait_for_offer(rig);
    rig.check(
        "typo: a capitalised word at the start of a sentence is offered",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "Teh" && c.replacement.eq_ignore_ascii_case("the")),
        format!("{offer:?}"),
    );
}

pub(crate) fn dismiss_and_decline(rig: &mut Rig) {
    let field = rig.a;
    finish_word(rig, field, "I think teh");
    let offer = wait_for_offer(rig);
    rig.check(
        "typo dismiss: setup offers the correction",
        offer.is_some(),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Dismiss);
    let seen = rig.settle(Duration::from_millis(1200));
    rig.check(
        "typo dismiss: escape hides it, replaces nothing and holds the completion",
        seen.iter().any(is_hide)
            && replaced(&seen).is_none()
            && !seen.iter().any(is_request)
            && get_text(field.edit) == "I think teh ",
        format!("{seen:?}"),
    );
    let end = text_length(field.edit);
    select_range(field.edit, end - 1, end);
    send_text(field.edit, "");
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "typo dismiss: a dismissed word is not offered again",
        offered(&seen).is_none(),
        format!("{seen:?}"),
    );
    rig.drain();
    rig.type_slowly(field.edit, "and recieve", KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
    let offer = wait_for_offer(rig);
    rig.check(
        "typo dismiss: another misspelling is still offered",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "recieve" && c.replacement == "receive"),
        format!("{offer:?}"),
    );
}

pub(crate) fn stale_accept(rig: &mut Rig) {
    let field = rig.a;
    finish_word(rig, field, "I think occured");
    rig.check(
        "typo stale: setup offers the correction",
        wait_for_offer(rig).is_some(),
        String::new(),
    );
    send_text(field.edit, "z");
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1000));
    rig.check(
        "typo stale: accept after the text moved on replaces nothing",
        replaced(&seen).is_none() && get_text(field.edit) == "I think occured z",
        format!("{:?}, {seen:?}", get_text(field.edit)),
    );
    finish_word(rig, field, "I think wich");
    rig.check(
        "typo stale: setup offers the correction again",
        wait_for_offer(rig).is_some(),
        String::new(),
    );
    send(field.edit, EM_SETSEL, 0, 6);
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1000));
    rig.check(
        "typo stale: accept over a selection replaces nothing",
        replaced(&seen).is_none() && get_text(field.edit) == "I think wich ",
        format!("{:?}", get_text(field.edit)),
    );
}

pub(crate) fn typed_past(rig: &mut Rig) {
    let field = rig.a;
    finish_word(rig, field, "I think seperate");
    rig.check(
        "typo past: setup offers the correction",
        wait_for_offer(rig).is_some(),
        String::new(),
    );
    send_text(field.edit, "z");
    let seen = rig.settle(Duration::from_millis(600));
    rig.check(
        "typo past: typing on withdraws the correction",
        seen.iter().any(is_hide) && replaced(&seen).is_none(),
        format!("{seen:?}"),
    );
    let end = text_length(field.edit);
    select_range(field.edit, end - 2, end);
    send_text(field.edit, "");
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
    let seen = rig.settle(Duration::from_millis(1200));
    rig.check(
        "typo past: a word typed past is not offered again",
        offered(&seen).is_none() && get_text(field.edit) == "I think seperate ",
        format!("{:?}, {seen:?}", get_text(field.edit)),
    );
}

pub(crate) fn fix_ending_like_the_typo(rig: &mut Rig) {
    let field = rig.a;
    finish_word(rig, field, "I want it ecause");
    let offer = wait_for_offer(rig);
    rig.check(
        "typo ending: a fix that ends with the typo is offered",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "ecause" && c.replacement == "because"),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Accept);
    let resumed = rig.wait_for(Duration::from_secs(2), is_request);
    rig.check(
        "typo ending: completions resume right after the fix",
        get_text(field.edit) == "I want it because " && resumed.is_some(),
        format!("{:?}, {resumed:?}", get_text(field.edit)),
    );
}

const SKIPPED: [(&str, &str); 12] = [
    ("an acronym", "Send it to KRTQ"),
    ("camel case", "call myVarr"),
    ("a word with digits", "order abc123"),
    ("a url", "see https://example.com/teh"),
    ("an email address", "write to teh@example"),
    ("a proper noun mid sentence", "my friend Teh"),
    ("a word under three letters", "I think ab"),
    ("a correct word", "I think the"),
    ("an identifier", "set my_teh"),
    ("a hyphenated compound", "a well-knwon"),
    (
        "another script under this layout",
        "\u{92e}\u{941}\u{91d}\u{947} \u{915}\u{932} \u{938}\u{941}\u{92c}\u{939}",
    ),
    (
        "a correct word in a long sentence",
        "Please let me know if you have any",
    ),
];

pub(crate) fn skips(rig: &mut Rig) {
    let field = rig.a;
    for (name, text) in SKIPPED {
        rig.drain();
        finish_word(rig, field, text);
        let seen = rig.settle(Duration::from_millis(900));
        rig.check(
            &format!("typo skip: {name} is never offered"),
            offered(&seen).is_none() && replaced(&seen).is_none(),
            format!("{text:?}: {seen:?}"),
        );
    }
    rig.fresh(field, "");
    rig.type_slowly(field.edit, "I think teh", KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, "\r");
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: a line break is not a word boundary",
        offered(&seen).is_none(),
        format!("{seen:?}"),
    );
    rig.fresh_at(field, "I think teh next", 11);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: text after the caret is never touched",
        offered(&seen).is_none() && requests(&seen).is_empty(),
        format!("{seen:?}"),
    );
    let locked = rig.locked;
    finish_word(rig, locked, "my teh");
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: a password field is never checked",
        offered(&seen).is_none(),
        format!("{seen:?}"),
    );
    rig.use_field(rig.a);
}

pub(crate) fn fix_after_a_no_break_space(rig: &mut Rig) {
    let field = rig.a;
    for (name, boundary) in [
        ("plain space", " "),
        ("no-break space", "\u{a0}"),
        ("no-break space again", "\u{a0}"),
    ] {
        rig.fresh(field, "");
        rig.type_slowly(field.edit, "Honestly, I think teh", KEY_GAP_MS);
        std::thread::sleep(SNAPSHOT_GAP);
        send_text(field.edit, boundary);
        let offer = wait_for_offer(rig);
        rig.check(
            &format!("typo ({name}): the misspelled word is offered its correction"),
            offer.as_ref().is_some_and(|c| {
                c.word == "teh" && c.replacement == "the" && c.boundary == BOUNDARY
            }),
            format!("{offer:?}"),
        );
        let before = get_text(field.edit);
        rig.key(KeyAction::Accept);
        let seen = rig.settle(Duration::from_millis(1500));
        let text = get_text(field.edit);
        rig.check(
            &format!("typo ({name}): accept replaces the word although the box holds {boundary:?}"),
            replaced(&seen).is_some_and(|c| c.word == "teh")
                && before == format!("Honestly, I think teh{boundary}")
                && text == "Honestly, I think the ",
            format!("before {before:?}, after {text:?}"),
        );
    }
    rig.use_field(rig.a);
}
