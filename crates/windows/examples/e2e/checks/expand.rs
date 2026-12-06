use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pith_core::{
    Action, Completion, CompletionRequest, Correction, Setting, StopReason, TriggerMode,
};
use pith_windows::{Inbound, KeyAction};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::EM_UNDO;

use crate::common::{screenshot, window_rect};
use crate::harness::actions::{is_hide, is_request, is_show, requests};
use crate::harness::edit::{get_text, send, send_text};
use crate::harness::insert::THROUGH_CLIPBOARD;
use crate::harness::rig::Rig;
use crate::harness::window::Field;

const MODEL_WAIT: Duration = Duration::from_secs(25);
const NOTE_LEAD: &str = "\nMessage:";

const REAL_NOTES: [&str; 6] = [
    "mtg tmrw 3pm ok?",
    "thx will send by fri",
    "mtg tmrw ok?",
    "cant make it tmrw, pls resched",
    "btw deploy is done, lmk if u r free",
    "pls send msg asap",
];

fn let_model_finish(rig: &Rig, before: usize) {
    let started = Instant::now();
    while rig.completion_count() == before && started.elapsed() < MODEL_WAIT {
        std::thread::sleep(Duration::from_millis(100));
    }
    rig.settle(Duration::from_millis(500));
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(300));
}

fn offer_of(seen: &[Action]) -> Option<&Correction> {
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

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn asked(rig: &Rig) -> Option<(u64, CompletionRequest)> {
    rig.key(KeyAction::Trigger);
    let (action, _) = rig.wait_for(Duration::from_secs(5), is_request)?;
    match action {
        Action::StartCompletion {
            generation,
            request,
        } => Some((generation, request)),
        _ => None,
    }
}

fn answer(rig: &Rig, generation: u64, text: &str) {
    let completion = Completion {
        text: text.to_string(),
        mean_logprob: Some(-0.1),
        first_word_logprob: Some(-0.1),
        tokens: text.split_whitespace().count(),
        prompt_tokens_evaluated: 0,
        stop: StopReason::Sentence,
    };
    rig.inbox.post(Inbound::Done(generation, Ok(completion)));
}

fn is_note_request(request: &CompletionRequest, line: &str) -> bool {
    request
        .prompt
        .ends_with(&format!("Note: {line}{NOTE_LEAD}"))
        && request.forced_prefix.is_empty()
        && request.max_line_breaks == 0
}

fn is_plain_request(request: &CompletionRequest) -> bool {
    !request.prompt.contains(NOTE_LEAD) && !request.prompt.contains("Rough notes")
}

fn offer_for(rig: &mut Rig, field: Field, text: &str, fake: &str) -> Option<Correction> {
    rig.fresh(field, text);
    let (generation, request) = asked(rig)?;
    let line = text.rsplit('\r').next().unwrap_or(text).trim();
    if !is_note_request(&request, line) {
        return None;
    }
    answer(rig, generation, fake);
    let (action, _) = rig.wait_for(Duration::from_secs(5), is_offer)?;
    match action {
        Action::Offer { correction, .. } => Some(correction),
        _ => None,
    }
}

fn silence_for(rig: &mut Rig, field: Field, text: &str, fake: &str) -> (bool, Vec<Action>) {
    rig.fresh(field, text);
    let Some((generation, request)) = asked(rig) else {
        return (false, Vec::new());
    };
    answer(rig, generation, fake);
    let seen = rig.settle(Duration::from_millis(1200));
    let line = text.rsplit('\r').next().unwrap_or(text).trim();
    (is_note_request(&request, line), seen)
}

pub(crate) fn expand_notes(rig: &mut Rig) {
    let field = rig.a;
    rig.apply(Setting::TriggerMode(TriggerMode::Manual));
    real_model(rig, field);
    apply_and_undo(rig, field);
    keeps_the_rest_of_the_box(rig, field);
    guard(rig, field);
    stale(rig, field);
    not_a_note(rig, field);
    switched_off(rig, field);
    rig.apply(Setting::TriggerMode(TriggerMode::Auto));
    THROUGH_CLIPBOARD.store(false, Ordering::SeqCst);
}

fn real_model(rig: &mut Rig, field: Field) {
    let mut offered = 0;
    let mut grounded = true;
    let mut asked_right = true;
    let mut report = Vec::new();
    for line in REAL_NOTES {
        rig.fresh(field, line);
        let before = rig.completion_count();
        let started = Instant::now();
        let request = asked(rig);
        asked_right &= request
            .as_ref()
            .is_some_and(|(_, request)| is_note_request(request, line));
        while rig.completion_count() == before && started.elapsed() < MODEL_WAIT {
            std::thread::sleep(Duration::from_millis(100));
        }
        let seen = rig.settle(Duration::from_millis(600));
        match offer_of(&seen) {
            Some(correction) => {
                offered += 1;
                grounded &= digits(&correction.replacement) == digits(line);
                report.push(format!("{line:?} -> {:?}", correction.replacement));
            }
            None => {
                let model = rig.completions_since(before);
                report.push(format!(
                    "{line:?} -> dropped, model said {:?}",
                    model.first().map(|c| c.text.as_str())
                ));
            }
        }
        rig.key(KeyAction::Dismiss);
        rig.settle(Duration::from_millis(300));
    }
    for row in &report {
        println!("[EXPAND] {row}");
    }
    rig.check(
        "expand real model: every note is asked as Note, Message with no continuation prefix",
        asked_right,
        format!("{report:?}"),
    );
    rig.check(
        "expand real model: an offered rewrite never changes a number of the line",
        grounded,
        format!("{report:?}"),
    );
    rig.check(
        &format!(
            "expand real model: {offered} of {} notes kept an offer after the guard (rate, not a pass mark)",
            REAL_NOTES.len()
        ),
        true,
        format!("{report:?}"),
    );
}

fn apply_and_undo(rig: &mut Rig, field: Field) {
    for (mode, through_clipboard) in [("selection insert", false), ("clipboard paste", true)] {
        THROUGH_CLIPBOARD.store(through_clipboard, Ordering::SeqCst);
        let line = "mtg tmrw 3pm ok?";
        let written = "Can we meet tomorrow at 3 PM? OK?";
        let offer = offer_for(rig, field, line, &format!(" {written}"));
        rig.check(
            &format!("expand ({mode}): the line is offered written out, replacing the whole line"),
            offer.as_ref().is_some_and(|c| {
                c.word == line && c.replacement == written && c.boundary.is_empty()
            }),
            format!("{offer:?}"),
        );
        if !through_clipboard {
            let label = offer.as_ref().map(|c| c.label().text);
            rig.check(
                "expand: the pill shows the written out line after an arrow",
                label.as_deref() == Some(&format!("\u{2192} {written}")),
                format!("{label:?}"),
            );
            screenshot(
                window_rect(HWND(field.host as _)),
                &rig.out_dir.join("e2e-expand.png"),
            );
        }
        let seen = rig.settle(Duration::from_millis(700));
        rig.check(
            &format!("expand ({mode}): no completion starts while the offer shows"),
            !seen.iter().any(is_request) && !seen.iter().any(is_show),
            format!("{seen:?}"),
        );
        let before = get_text(field.edit);
        rig.key(KeyAction::Accept);
        let seen = rig.settle(Duration::from_millis(1500));
        let text = get_text(field.edit);
        rig.check(
            &format!("expand ({mode}): accept replaces exactly the line with the written out text"),
            replaced(&seen).is_some_and(|c| c.word == line) && before == line && text == written,
            format!("before {before:?}, after {text:?}"),
        );
        let snapshot = rig.read(field);
        rig.check(
            &format!("expand ({mode}): the caret ends after the new text with nothing selected"),
            snapshot
                .as_ref()
                .is_some_and(|s| s.before == written && !s.has_selection),
            format!("{:?}", snapshot.map(|s| (s.before, s.has_selection))),
        );
        rig.check(
            &format!("expand ({mode}): the offer hides"),
            seen.iter().any(is_hide),
            format!("{seen:?}"),
        );
        let undone = send(field.edit, EM_UNDO, 0, 0) != 0;
        let after = get_text(field.edit);
        rig.check(
            &format!("expand ({mode}): one undo brings back the shorthand"),
            undone && after == line,
            format!("undone {undone}, after {after:?}"),
        );
    }
    THROUGH_CLIPBOARD.store(false, Ordering::SeqCst);
}

fn keeps_the_rest_of_the_box(rig: &mut Rig, field: Field) {
    let offer = offer_for(
        rig,
        field,
        "Agenda for today\rthx will send by fri ",
        "Thanks, I will send it by Friday.",
    );
    rig.check(
        "expand lines: only the last line is offered and its trailing space is kept as the boundary",
        offer.as_ref().is_some_and(|c| {
            c.word == "thx will send by fri"
                && c.replacement == "Thanks, I will send it by Friday."
                && c.boundary == " "
        }),
        format!("{offer:?}"),
    );
    let before = get_text(field.edit);
    rig.key(KeyAction::Accept);
    rig.settle(Duration::from_millis(1500));
    let text = get_text(field.edit);
    rig.check(
        "expand lines: the first line and the trailing space are untouched",
        text == before.replace("thx will send by fri", "Thanks, I will send it by Friday.")
            && text.starts_with("Agenda for today")
            && text.ends_with("Friday. "),
        format!("{text:?}"),
    );
}

fn guard(rig: &mut Rig, field: Field) {
    let rows = [
        (
            "a time the line never had",
            "mtg tmrw ok?",
            "Can we meet tomorrow at 3 PM?",
        ),
        (
            "a time word for another time",
            "mtg tmrw 3pm ok?",
            "Can we meet tomorrow at noon at 3 PM?",
        ),
        (
            "another number",
            "mtg tmrw 3pm ok?",
            "Can we meet tomorrow at 4 PM?",
        ),
        (
            "a number left out",
            "mtg tmrw 3pm ok?",
            "Can we meet tomorrow?",
        ),
        (
            "a name",
            "thx will send by fri",
            "Thanks John, I will send it by Friday.",
        ),
        (
            "another day",
            "thx will send by fri",
            "Thanks, I will send it by Monday.",
        ),
        (
            "the line unchanged",
            "thx will send by fri",
            "thx will send by fri",
        ),
        ("nothing", "thx will send by fri", ""),
    ];
    for (name, line, fake) in rows {
        let (asked_as_note, seen) = silence_for(rig, field, line, fake);
        rig.check(
            &format!(
                "expand guard: a rewrite with {name} is dropped, nothing shows and nothing changes"
            ),
            asked_as_note
                && offer_of(&seen).is_none()
                && !seen.iter().any(is_show)
                && requests(&seen).is_empty()
                && get_text(field.edit) == line,
            format!("{line:?} / {fake:?}: {seen:?}"),
        );
    }
    let offer = offer_for(rig, field, "mtg tmrw ok?", " Can we meet tomorrow?");
    rig.check(
        "expand guard: a rewrite that adds nothing is kept",
        offer
            .as_ref()
            .is_some_and(|c| c.replacement == "Can we meet tomorrow?"),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(300));
}

fn stale(rig: &mut Rig, field: Field) {
    let offer = offer_for(
        rig,
        field,
        "mtg tmrw 3pm ok?",
        "Can we meet tomorrow at 3 PM? OK?",
    );
    rig.check(
        "expand stale: setup offers the rewrite",
        offer.is_some(),
        format!("{offer:?}"),
    );
    send_text(field.edit, "z");
    let seen = rig.settle(Duration::from_millis(700));
    rig.check(
        "expand stale: typing on withdraws the offer",
        seen.iter().any(is_hide) && replaced(&seen).is_none(),
        format!("{seen:?}"),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(800));
    rig.check(
        "expand stale: accept after the text moved on replaces nothing",
        replaced(&seen).is_none() && get_text(field.edit) == "mtg tmrw 3pm ok?z",
        format!("{:?}, {seen:?}", get_text(field.edit)),
    );
}

fn not_a_note(rig: &mut Rig, field: Field) {
    for (name, line) in [
        ("an ordinary sentence", "Hi Sarah, thanks for sending the"),
        ("one abbreviation", "thanks, see you fri"),
        ("a single mark", "ok"),
        ("a link", "ok see https://example.com pls"),
    ] {
        rig.fresh(field, line);
        let before = rig.completion_count();
        let asked = asked(rig);
        rig.check(
            &format!("expand skip: {name} is asked the usual way, not as a note"),
            asked
                .as_ref()
                .is_none_or(|(_, request)| is_plain_request(request)),
            format!("{line:?}: {:?}", asked.map(|(_, request)| request.prompt)),
        );
        let_model_finish(rig, before);
    }
}

fn switched_off(rig: &mut Rig, field: Field) {
    rig.apply(Setting::ExpandNotes(false));
    let line = "mtg tmrw 3pm ok?";
    rig.fresh(field, line);
    let before = rig.completion_count();
    let off = asked(rig);
    rig.check(
        "expand setting: with the switch off a note is asked the usual way",
        off.as_ref()
            .is_some_and(|(_, request)| is_plain_request(request)),
        format!("{:?}", off.map(|(_, request)| request.prompt)),
    );
    let_model_finish(rig, before);
    rig.apply(Setting::ExpandNotes(true));
    rig.fresh(field, line);
    let before = rig.completion_count();
    let on = asked(rig);
    rig.check(
        "expand setting: switching it back on applies at once",
        on.as_ref()
            .is_some_and(|(_, request)| is_note_request(request, line)),
        format!("{:?}", on.map(|(_, request)| request.prompt)),
    );
    let_model_finish(rig, before);
}
