use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pith_core::{
    Action, Completion, CompletionRequest, Correction, Setting, StopReason, TabAccepts, TriggerMode,
};
use pith_windows::{Inbound, KeyAction};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::EM_UNDO;

use crate::common::{screenshot, window_rect};
use crate::harness::actions::{inserted, is_hide, is_request, is_show, requests};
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
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(300));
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
            "a longer word the shorthand does not mean",
            "cant make it, resched to mon?",
            "Can't make it, reschedule to this month?",
        ),
        (
            "a friend where the day was meant",
            "thx will send by fri",
            "Thanks, I will send it by my friend.",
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
                "expand guard: a rewrite with {name} is dropped, the line is completed the usual way and nothing changes"
            ),
            asked_as_note
                && offer_of(&seen).is_none()
                && requests(&seen).len() == 1
                && requests(&seen).iter().all(|request| is_plain_request(request))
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
    contractions(rig, field);
}

fn contractions(rig: &mut Rig, field: Field) {
    for (name, line, written) in [
        (
            "a contraction with will",
            "thx, will do eod",
            "Thanks, I'll do it by EOD",
        ),
        (
            "I am written as I'm",
            "pls note i am out tmrw",
            "Please note I'm out tomorrow.",
        ),
    ] {
        let offer = offer_for(rig, field, line, &format!(" {written}"));
        rig.check(
            &format!("expand contractions: a rewrite with {name} is offered"),
            offer.as_ref().is_some_and(|c| c.replacement == written),
            format!("{line:?}: {offer:?}"),
        );
        rig.key(KeyAction::Dismiss);
        rig.settle(Duration::from_millis(300));
    }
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

const ACRONYM_LINES: [&str; 2] = ["fix the CSS and JS bugs", "Send my CV to HR"];
const NOTE_WITH_ACRONYM: &str = "pls fix the CSS bug asap";
const DRIFT_NOTE: &str = "btw deploy is done, lmk if u r free";
const FOLLOW_UP: &str = " and I will check the logs";

pub(crate) fn acronyms_are_not_notes(rig: &mut Rig) {
    let field = rig.a;
    rig.apply(Setting::TriggerMode(TriggerMode::Manual));
    for line in ACRONYM_LINES {
        rig.fresh(field, line);
        let before = rig.completion_count();
        let request = asked(rig);
        rig.check(
            &format!("expand acronym: {line:?} with the force key is a normal completion"),
            request
                .as_ref()
                .is_some_and(|(_, request)| is_plain_request(request)),
            format!("{:?}", request.map(|(_, request)| request.prompt)),
        );
        let_model_finish(rig, before);
    }
    rig.fresh(field, NOTE_WITH_ACRONYM);
    let before = rig.completion_count();
    let request = asked(rig);
    rig.check(
        "expand acronym: a real abbreviation next to an acronym is still a note",
        request
            .as_ref()
            .is_some_and(|(_, request)| is_note_request(request, NOTE_WITH_ACRONYM)),
        format!("{:?}", request.map(|(_, request)| request.prompt)),
    );
    let_model_finish(rig, before);
    rig.apply(Setting::TriggerMode(TriggerMode::Auto));
}

fn followed_up(seen: &[Action], note_generation: u64) -> Option<(u64, CompletionRequest)> {
    seen.iter().find_map(|action| match action {
        Action::StartCompletion {
            generation,
            request,
        } if *generation != note_generation => Some((*generation, request.clone())),
        _ => None,
    })
}

fn rewrite_dropped(rig: &mut Rig, field: Field, name: &str, line: &str, fake: &str) {
    rig.fresh(field, line);
    let Some((generation, request)) = asked(rig) else {
        return rig.check(&format!("expand drift: {name}"), false, "no request".into());
    };
    answer(rig, generation, fake);
    let follow = rig.wait_for(Duration::from_secs(5), |action| {
        is_request(action) || matches!(action, Action::Offer { .. })
    });
    let seen: Vec<Action> = follow.into_iter().map(|(action, _)| action).collect();
    let followed = followed_up(&seen, generation);
    rig.check(
        &format!(
            "expand drift: a rewrite that {name} is dropped and the line is completed the usual way"
        ),
        is_note_request(&request, line)
            && offer_of(&seen).is_none()
            && followed
                .as_ref()
                .is_some_and(|(_, request)| is_plain_request(request))
            && get_text(field.edit) == line,
        format!("{line:?} / {fake:?}: {seen:?}"),
    );
    let Some((follow_generation, _)) = followed else {
        return;
    };
    answer(rig, follow_generation, FOLLOW_UP);
    let shown = rig.wait_show(Duration::from_secs(5));
    rig.check(
        &format!("expand drift: after {name} the usual completion shows"),
        shown
            .as_deref()
            .is_some_and(|text| text.trim_start().starts_with("and I will")),
        format!("{shown:?}"),
    );
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(300));
}

pub(crate) fn drifting_rewrites_fall_back(rig: &mut Rig) {
    let field = rig.a;
    rig.apply(Setting::TriggerMode(TriggerMode::Manual));
    rewrite_dropped(
        rig,
        field,
        "adds a sentence of its own",
        DRIFT_NOTE,
        "By the way, the deploy is done. Let me know if you want any changes.",
    );
    rewrite_dropped(
        rig,
        field,
        "leaves out the question",
        DRIFT_NOTE,
        "By the way, the deploy is done.",
    );
    rewrite_dropped(
        rig,
        field,
        "turns the meaning around",
        "mtg tmrw ok?",
        "Can we not meet tomorrow?",
    );
    let offer = offer_for(
        rig,
        field,
        DRIFT_NOTE,
        " By the way, the deploy is done. Let me know if you are free.",
    );
    rig.check(
        "expand drift: a faithful rewrite is still offered",
        offer.as_ref().is_some_and(|c| {
            c.replacement == "By the way, the deploy is done. Let me know if you are free."
        }),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(300));
    rig.apply(Setting::TriggerMode(TriggerMode::Auto));
}

pub(crate) fn tab_takes_the_phrase_over_an_abbreviation(rig: &mut Rig) {
    let field = rig.a;
    rig.apply(Setting::TriggerMode(TriggerMode::Manual));
    rig.apply(Setting::TabAccepts(TabAccepts::Phrase));
    let rows = [
        (
            "Could you please",
            " ask Dr. Patel about it",
            " ask Dr. Patel about it",
        ),
        (
            "Please send it",
            " to St. Louis, then wait",
            " to St. Louis,",
        ),
        ("I met", " J. Smith for lunch, ok", " J. Smith for lunch,"),
        (
            "Sounds good,",
            " see you at 5. Thanks for the update, bye",
            " see you at 5.",
        ),
        ("The upload", " took 5 ms. Then we left", " took 5 ms."),
    ];
    for (prefix, fake, expected) in rows {
        rig.fresh(field, prefix);
        let Some((generation, _)) = asked(rig) else {
            rig.check("tab abbreviation setup", false, format!("{prefix:?}"));
            continue;
        };
        answer(rig, generation, fake);
        let shown = rig.wait_show(Duration::from_secs(5));
        rig.key(KeyAction::Accept);
        let seen = rig.settle(Duration::from_millis(600));
        let landed = inserted(&seen).concat();
        rig.check(
            &format!("tab over {fake:?} takes the phrase {expected:?}"),
            landed == expected && get_text(field.edit) == format!("{prefix}{expected}"),
            format!("shown {shown:?}, inserted {landed:?}"),
        );
        rig.key(KeyAction::Dismiss);
        rig.settle(Duration::from_millis(300));
    }
    rig.apply(Setting::TabAccepts(TabAccepts::All));
    rig.apply(Setting::TriggerMode(TriggerMode::Auto));
}
