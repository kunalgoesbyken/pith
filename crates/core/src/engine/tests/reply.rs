use super::*;
use crate::{
    CueKind, Gate, Nearby, RawCue, Recalled, TabAccepts, build_reply, reply_suggestion, suggestion,
};

const MESSAGE: &str = "Hi, can you send the signed contract by Friday?";

fn nearby(kind: CueKind) -> Nearby {
    Nearby::shape(vec![RawCue::new(kind, None, MESSAGE)], "", "")
}

fn reply_box(before: &str, kind: CueKind) -> FieldSnapshot {
    FieldSnapshot {
        nearby: nearby(kind),
        ..field(before)
    }
}

fn asked(engine: &mut Engine) -> (u64, crate::CompletionRequest) {
    let out = engine.handle(Event::Trigger);
    match out.as_slice() {
        [
            Action::StartCompletion {
                generation,
                request,
            },
        ] => (*generation, request.clone()),
        _ => panic!("{out:?}"),
    }
}

#[test]
fn the_force_key_in_an_empty_box_with_a_message_asks_for_a_long_reply() {
    let config = Config::default();
    let mut engine = Engine::new(config.clone());
    engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    let (_, request) = asked(&mut engine);
    assert_eq!(request.max_tokens, config.reply_max_tokens);
    assert!(request.max_tokens > config.max_tokens);
    assert!(request.max_sentences > 1);
    assert_eq!(request.min_continue_logprob, f32::NEG_INFINITY);
    assert!(request.prompt.contains(MESSAGE), "{}", request.prompt);
}

#[test]
fn only_an_empty_or_near_empty_box_with_a_message_gets_a_reply() {
    let config = Config::default();
    let rows = [
        ("", CueKind::Message, true),
        ("Hi", CueKind::Message, true),
        ("Hi Sarah, thanks", CueKind::Message, false),
        ("", CueKind::Text, false),
        ("", CueKind::FieldLabel, false),
    ];
    for (before, kind, reply) in rows {
        let mut engine = Engine::new(config.clone());
        engine.handle(Event::Field(Some(reply_box(before, kind))));
        let out = engine.handle(Event::Trigger);
        let request = match out.as_slice() {
            [Action::StartCompletion { request, .. }] => Some(request.max_tokens),
            _ => None,
        };
        let wanted = match (before.is_empty(), reply) {
            (_, true) => Some(config.reply_max_tokens),
            (false, false) => Some(config.max_tokens),
            (true, false) => None,
        };
        assert_eq!(request, wanted, "{before:?} {kind:?}");
    }
}

#[test]
fn no_reply_without_nearby_text_and_other_skips_still_apply() {
    let mut off = Engine::new(Config {
        nearby_context: false,
        ..Config::default()
    });
    off.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    assert!(off.handle(Event::Trigger).is_empty());
    for change in [
        (|f: &mut FieldSnapshot| f.is_password = true) as fn(&mut FieldSnapshot),
        |f| f.composing = true,
        |f| f.has_selection = true,
        |f| f.app = crate::apps::TERMINAL.into(),
        |f| f.after = " tail".into(),
    ] {
        let mut engine = Engine::new(Config {
            apps: &crate::apps::TESTED,
            ..Config::default()
        });
        let mut blocked = reply_box("", CueKind::Message);
        change(&mut blocked);
        engine.handle(Event::Field(Some(blocked)));
        assert!(engine.handle(Event::Trigger).is_empty());
    }
}

#[test]
fn typing_never_asks_for_a_reply() {
    let mut engine = Engine::new(Config::default());
    let out = engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    assert!(no_model_work(&out), "{out:?}");
    let out = engine.handle(Event::Field(Some(reply_box("Hi", CueKind::Message))));
    assert!(no_model_work(&out), "{out:?}");
    let out = engine.handle(Event::Field(Some(reply_box(
        "Hi Sarah, thanks",
        CueKind::Message,
    ))));
    let Some(Action::ScheduleDebounce { generation, .. }) = out.last().cloned() else {
        panic!("{out:?}")
    };
    let out = engine.handle(Event::DebounceElapsed(generation));
    let [Action::StartCompletion { request, .. }] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert_eq!(request.max_tokens, Config::default().max_tokens);
    assert_eq!(request.max_sentences, 1);
}

#[test]
fn the_reply_stays_when_the_box_is_polled_and_tab_takes_all_of_it_even_in_phrase_mode() {
    let reply = " Hi Sarah, yes I can send it today. I will also copy Daniel. Thanks.";
    let mut engine = Engine::new(Config {
        tab_accepts: TabAccepts::Phrase,
        accept_race_ms: 0,
        ..Config::default()
    });
    engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    let (generation, _) = asked(&mut engine);
    let out = engine.handle(Event::Completed {
        generation,
        result: Ok(completion(reply)),
    });
    assert!(matches!(out.as_slice(), [Action::Show { .. }]), "{out:?}");
    engine.handle(Event::Drawn(Drawn::Shown(0)));
    for _ in 0..3 {
        let out = engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
        assert!(out.is_empty(), "{out:?}");
    }
    assert_eq!(engine.suggestion(), Some(reply));
    let out = engine.handle(Event::Accept);
    assert_eq!(out[0], Action::Insert(reply.into()));
}

#[test]
fn a_cut_reply_keeps_whole_sentences_and_one_line_while_the_asked_path_is_unchanged() {
    let config = Config {
        max_words: 12,
        ..Config::default()
    };
    let after = crate::After::default();
    let cut = Completion {
        stop: StopReason::MaxTokens,
        ..completion(" Yes I can send it today. I will also copy Daniel and then we")
    };
    let asked = suggestion(&cut, "", &after, &config, Gate::Asked, "");
    assert_eq!(
        asked.as_deref(),
        Some(" Yes I can send it today. I will also copy Daniel and")
    );
    let rows = [
        (cut, Some(" Yes I can send it today.")),
        (
            Completion {
                stop: StopReason::MaxTokens,
                ..completion(" Yes I can send it today and then we")
            },
            None,
        ),
        (
            completion(" Yes. I will copy Daniel. Thanks."),
            Some(" Yes. I will copy Daniel. Thanks."),
        ),
        (
            completion(" Dear Sarah,\n\nYes I can send it today."),
            Some(" Dear Sarah, Yes I can send it today."),
        ),
    ];
    let field = FieldSnapshot::default();
    for (reply, expected) in rows {
        let text = reply_suggestion(&reply, &field, &config, "");
        assert_eq!(text.as_deref(), expected, "{:?}", reply.text);
    }
}

#[test]
fn the_reply_prompt_puts_the_message_last_drops_ui_labels_and_ends_with_the_lead() {
    let nearby = Nearby::shape(
        vec![
            RawCue::new(CueKind::Message, None, MESSAGE),
            RawCue::new(CueKind::FieldLabel, None, "Message Body"),
            RawCue::new(CueKind::FormValue, Some("To"), "Sarah Chen"),
        ],
        "",
        "",
    );
    let config = Config::default();
    let primer = crate::Primer::default();
    for (before, prompt, forced_prefix) in [
        (
            "",
            format!("To: Sarah Chen\n{MESSAGE}\n\nMy reply to this message:\n"),
            "",
        ),
        (
            "Hi th",
            format!("To: Sarah Chen\n{MESSAGE}\n\nMy reply to this message:\nHi"),
            " th",
        ),
    ] {
        let field = FieldSnapshot {
            nearby: nearby.clone(),
            ..field(before)
        };
        let request = build_reply(&field, &config, &primer, &Recalled::default());
        assert_eq!(request.prompt, prompt, "{before:?}");
        assert_eq!(request.forced_prefix, forced_prefix, "{before:?}");
        assert_eq!(request.field_id, field.field_id);
        assert_eq!(request.max_line_breaks, 2);
    }
}

#[test]
fn a_local_server_on_this_computer_gets_no_reply_request() {
    let mut engine = Engine::new(Config {
        remote_url: Some("http://127.0.0.1:8080".into()),
        ..Config::default()
    });
    engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    assert!(engine.handle(Event::Trigger).is_empty());
}

#[test]
fn the_reply_decision_is_kept_from_the_moment_the_key_was_pressed() {
    let mut engine = Engine::new(Config::default());
    engine.handle(Event::Field(Some(reply_box("", CueKind::Message))));
    let (generation, _) = asked(&mut engine);
    engine.handle(Event::Field(Some(reply_box("", CueKind::Text))));
    let out = engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" Dear Sarah,\n\nYes I can.")),
    });
    assert!(
        matches!(out.as_slice(), [Action::Show { cuts, .. }] if cuts[0] == " Dear Sarah, Yes I can."),
        "{out:?}"
    );
}
