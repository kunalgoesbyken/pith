use std::sync::atomic::Ordering;
use std::time::Duration;

use pith_core::{Action, Config, Correction, Setting};
use pith_windows::{APPS, KeyAction};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::{EM_SETSEL, EM_UNDO};

use super::style::{PRIVATE_TITLE, TARGET_TITLE};
use crate::common::{screenshot, window_rect};
use crate::harness::actions::{is_hide, is_request, is_show, requests};
use crate::harness::edit::{get_text, select_range, send, send_text, set_text, text_length};
use crate::harness::insert::{THROUGH_CLIPBOARD, fail_next_insert};
use crate::harness::rig::Rig;
use crate::harness::text::tail;
use crate::harness::window::{Field, set_title};

const KEY_GAP_MS: u64 = 25;
const SNAPSHOT_GAP: Duration = Duration::from_millis(70);
const BOUNDARY: &str = " ";
const OFFER_WAIT: Duration = Duration::from_secs(5);
const SETUP_ATTEMPTS: usize = 3;
const LATE_SPELLING: Duration = Duration::from_millis(1500);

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

pub(crate) fn finish_word(rig: &Rig, field: Field, text: &str) {
    finish_with(rig, field, text, BOUNDARY);
}

fn finish_with(rig: &Rig, field: Field, text: &str, boundary: &str) {
    rig.fresh(field, "");
    rig.type_slowly(field.edit, text, KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, boundary);
}

fn retype_boundary(field: Field, boundary: &str) {
    let end = text_length(field.edit);
    select_range(field.edit, end - 1, end);
    send_text(field.edit, "");
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, boundary);
}

fn wait_for_offer(rig: &Rig) -> Option<Correction> {
    let (action, _) = rig.wait_for(OFFER_WAIT, is_offer)?;
    match action {
        Action::Offer { correction, .. } => Some(correction),
        _ => None,
    }
}

pub(crate) fn offer_after(rig: &Rig, field: Field) -> Option<Correction> {
    offer_after_with(rig, field, BOUNDARY)
}

fn offer_after_with(rig: &Rig, field: Field, boundary: &str) -> Option<Correction> {
    for attempt in 1..=SETUP_ATTEMPTS {
        if let Some(offer) = wait_for_offer(rig) {
            if attempt > 1 {
                println!("[INFO] typo setup needed {attempt} attempts");
            }
            return Some(offer);
        }
        if attempt < SETUP_ATTEMPTS {
            retype_boundary(field, boundary);
        }
    }
    None
}

pub(crate) fn offer_and_apply(rig: &mut Rig) {
    let field = rig.a;
    for (mode, through_clipboard) in [("selection insert", false), ("clipboard paste", true)] {
        THROUGH_CLIPBOARD.store(through_clipboard, Ordering::SeqCst);
        finish_word(rig, field, "Honestly, I think teh");
        let offer = offer_after(rig, field);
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
    let offer = offer_after(rig, field);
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
    let offer = offer_after(rig, field);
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
    let (saved, kept) = saved_skip(rig, "teh");
    rig.check(
        "typo dismiss: escape saves the word so it stays quiet after a restart",
        kept,
        saved,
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
    let offer = offer_after(rig, field);
    rig.check(
        "typo dismiss: another misspelling is still offered",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "recieve" && c.replacement == "receive"),
        format!("{offer:?}"),
    );
    rig.apply(Setting::TypoUnskip("teh".into()));
    dismiss_in_private(rig);
}

fn saved_skip(rig: &Rig, word: &str) -> (String, bool) {
    let saved = std::fs::read_to_string(rig.data_dir.join("config.toml")).unwrap_or_default();
    let kept = Config::from_toml(&saved, &APPS).is_ok_and(|config| config.skips_typo(word));
    (saved, kept)
}

fn dismiss_in_private(rig: &mut Rig) {
    let field = rig.a;
    set_title(field, PRIVATE_TITLE);
    finish_word(rig, field, "I am definately");
    let offer = offer_after(rig, field);
    rig.key(KeyAction::Dismiss);
    let seen = rig.settle(Duration::from_millis(1200));
    let (saved, kept) = saved_skip(rig, "definately");
    rig.check(
        "typo dismiss: escape in a private window saves no word",
        offer.is_some() && seen.iter().any(is_hide) && !kept,
        format!("{offer:?} {seen:?} {saved}"),
    );
    set_title(field, TARGET_TITLE);
}

pub(crate) fn failed_paste_keeps_the_word(rig: &mut Rig) {
    let field = rig.a;
    THROUGH_CLIPBOARD.store(false, Ordering::SeqCst);
    finish_word(rig, field, "Honestly, I think beleive");
    rig.check(
        "typo failed paste: setup offers the correction",
        offer_after(rig, field).is_some(),
        String::new(),
    );
    fail_next_insert();
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1500));
    let snapshot = rig.read(field);
    rig.check(
        "typo failed paste: the word is kept and no longer selected",
        get_text(field.edit) == "Honestly, I think beleive "
            && seen
                .iter()
                .any(|action| matches!(action, Action::Collapse { .. }))
            && snapshot
                .as_ref()
                .is_some_and(|s| s.before == "Honestly, I think beleive " && !s.has_selection),
        format!(
            "{:?}, {:?}",
            get_text(field.edit),
            snapshot.map(|s| (s.before, s.has_selection))
        ),
    );
    send_text(field.edit, "x");
    rig.check(
        "typo failed paste: the next key adds to the word instead of replacing it",
        get_text(field.edit) == "Honestly, I think beleive x",
        format!("{:?}", get_text(field.edit)),
    );
}

pub(crate) fn stale_accept(rig: &mut Rig) {
    let field = rig.a;
    finish_word(rig, field, "I think occured");
    rig.check(
        "typo stale: setup offers the correction",
        offer_after(rig, field).is_some(),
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
        offer_after(rig, field).is_some(),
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
        offer_after(rig, field).is_some(),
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
    let offer = offer_after(rig, field);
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

const UNUSED_TYPO: &str = "ecause";

const SKIPPED: [(&str, &str); 12] = [
    ("an acronym", "Send it to KRTQ"),
    ("camel case", "call myVarr"),
    ("a word with digits", "order abc123"),
    ("a url", "see https://example.com/ecause"),
    ("an email address", "write to ecause@example"),
    ("a proper noun mid sentence", "my friend Ecause"),
    ("a word under three letters", "I think ab"),
    ("a correct word", "I think the"),
    ("an identifier", "set my_ecause"),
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
    rig.type_slowly(field.edit, &format!("I think {UNUSED_TYPO}"), KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, "\r");
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: a line break is not a word boundary",
        offered(&seen).is_none(),
        format!("{seen:?}"),
    );
    let sentence = format!("I think {UNUSED_TYPO} next");
    rig.fresh_at(field, &sentence, "I think ".len() + UNUSED_TYPO.len());
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, BOUNDARY);
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: text after the caret is never touched",
        offered(&seen).is_none() && requests(&seen).is_empty(),
        format!("{seen:?}"),
    );
    let locked = rig.locked;
    finish_word(rig, locked, &format!("my {UNUSED_TYPO}"));
    let seen = rig.settle(Duration::from_millis(900));
    rig.check(
        "typo skip: a password field is never checked",
        offered(&seen).is_none(),
        format!("{seen:?}"),
    );
    rig.leave_password(field);
    finish_word(rig, field, &format!("I think {UNUSED_TYPO}"));
    let control = offer_after(rig, field);
    rig.check(
        "typo skip: control, the word these rows use is offered when nothing forbids it",
        control
            .as_ref()
            .is_some_and(|c| c.word == UNUSED_TYPO && c.replacement == "because"),
        format!("{control:?}"),
    );
}

pub(crate) fn fix_after_a_no_break_space(rig: &mut Rig) {
    let field = rig.a;
    for (name, boundary) in [
        ("plain space", " "),
        ("no-break space", "\u{a0}"),
        ("no-break space again", "\u{a0}"),
    ] {
        finish_with(rig, field, "Honestly, I think teh", boundary);
        let offer = offer_after_with(rig, field, boundary);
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

pub(crate) fn late_spelling(rig: &mut Rig) {
    let field = rig.a;
    rig.faults.slow_spelling(LATE_SPELLING);
    finish_word(rig, field, "Honestly, I think teh");
    let offer = wait_for_offer(rig);
    rig.faults.slow_spelling(Duration::ZERO);
    rig.check(
        "typo late: a result that comes after the completion started still gets its offer",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "teh" && c.replacement == "the"),
        format!("{offer:?}"),
    );
    let seen = rig.settle(Duration::from_millis(1200));
    rig.check(
        "typo late: the completion is withdrawn while the offer shows",
        !seen.iter().any(is_show),
        format!("{seen:?}"),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "typo late: accept replaces exactly the word",
        replaced(&seen).is_some_and(|c| c.word == "teh")
            && get_text(field.edit) == "Honestly, I think the ",
        format!("{:?}", get_text(field.edit)),
    );
}

pub(crate) fn served_read_fails_once(rig: &mut Rig) {
    let field = rig.a;
    rig.fresh(field, "");
    rig.type_slowly(field.edit, "Honestly, I think we should meet", KEY_GAP_MS);
    rig.settle(Duration::from_millis(1500));
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(500));
    rig.faults.fail_served_reads(1);
    rig.key(KeyAction::Trigger);
    let asked = rig.wait_for(OFFER_WAIT, is_request);
    rig.faults.fail_served_reads(0);
    rig.check(
        "typo read: one failed read does not drop Suggest now",
        asked.is_some(),
        format!("{:?}", asked.map(|(action, _)| action)),
    );
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(400));
}

pub(crate) fn word_arrives_in_one_snapshot(rig: &mut Rig) {
    let field = rig.a;
    rig.fresh(field, "Honestly, I think te");
    set_text(field.edit, "Honestly, I think teh ");
    let offer = wait_for_offer(rig);
    rig.check(
        "typo jump: a word and its space arriving in one snapshot is still checked",
        offer
            .as_ref()
            .is_some_and(|c| c.word == "teh" && c.replacement == "the" && c.boundary == BOUNDARY),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "typo jump: accept replaces exactly the word",
        replaced(&seen).is_some_and(|c| c.word == "teh")
            && get_text(field.edit) == "Honestly, I think the ",
        format!("{:?}", get_text(field.edit)),
    );
}
