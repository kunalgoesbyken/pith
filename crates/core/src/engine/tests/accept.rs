use std::time::{Duration, Instant};

use super::*;
use crate::TabAccepts;

fn accepted_insert(config: Config, before: &str, text: &str, event: Event) -> String {
    let mut engine = Engine::new(config);
    suggest(&mut engine, before, text);
    let out = engine.handle(event);
    out.into_iter()
        .find_map(|action| match action {
            Action::Insert(text) => Some(text),
            _ => None,
        })
        .unwrap_or_default()
}

fn spaced() -> Config {
    Config {
        smart_space: true,
        ..Config::default()
    }
}

#[test]
fn tab_can_finish_the_last_suggested_word_after_space() {
    let mut engine = Engine::new(Config::default()).with_space_recovery();
    suggest(&mut engine, "Please sign the contr", "act by Friday");
    let out = engine.handle(Event::Field(Some(field("Please sign the contr "))));
    assert!(matches!(out.as_slice(), [Action::Offer { correction, .. }]
        if correction.current() == "contr " && correction.corrected() == "contract "));
    engine.handle(Event::Drawn(crate::Drawn::Shown(0)));
    let out = engine.handle(Event::Accept);
    let Action::Replace { id, .. } = out[0] else {
        panic!("{out:?}")
    };
    let out = engine.handle(Event::Selected {
        id,
        outcome: crate::SelectOutcome::Selected {
            field_id: 1,
            text: "contr ".into(),
        },
    });
    assert_eq!(out, [Action::Overwrite("contract ".into())]);
}

#[test]
fn a_space_offer_is_dropped_after_typing_or_switching_fields() {
    for next in [
        field("Please sign the contr x"),
        FieldSnapshot {
            field_id: 2,
            ..field("Please sign the contr ")
        },
    ] {
        let mut engine = Engine::new(Config::default()).with_space_recovery();
        suggest(&mut engine, "Please sign the contr", "act by Friday");
        engine.handle(Event::Field(Some(field("Please sign the contr "))));
        engine.handle(Event::Drawn(crate::Drawn::Shown(0)));
        engine.handle(Event::Field(Some(next)));
        assert!(engine.handle(Event::Accept).is_empty());
    }
}

#[test]
fn a_second_space_keeps_the_suggested_next_word_for_tab() {
    let mut engine = Engine::new(Config::default()).with_space_recovery();
    suggest(&mut engine, "Please sign the ", "contract by Friday");
    engine.handle(Event::Field(Some(field("Please sign the  "))));
    engine.handle(Event::Drawn(crate::Drawn::Shown(0)));
    assert!(
        engine
            .handle(Event::Accept)
            .contains(&Action::Insert("contract".into()))
    );
}

#[test]
fn trailing_space_only_closes_a_whole_final_word() {
    let cases = [
        ("Please sign the", " contract", Event::Accept, " contract "),
        ("Please sign the contr", "act", Event::Accept, "act "),
        (
            "Please sign the",
            " contract by Friday",
            Event::AcceptWord,
            " contract",
        ),
        (
            "Please sign the",
            " contract by Friday.",
            Event::Accept,
            " contract by Friday.",
        ),
        ("Please sign the", " contract,", Event::Accept, " contract,"),
        ("我们周末去市场的时候我喜欢", "苹果", Event::Accept, "苹果"),
    ];
    for (before, text, event, expected) in cases {
        let inserted = accepted_insert(spaced(), before, text, event.clone());
        assert_eq!(inserted, expected, "{before:?} + {text:?}");
    }
}

#[test]
fn trailing_space_is_off_by_default_never_doubles_and_does_not_reset_the_engine() {
    let off = accepted_insert(
        Config::default(),
        "Please sign the",
        " contract",
        Event::Accept,
    );
    assert_eq!(off, " contract");

    let mut engine = Engine::new(spaced());
    let snapshot = FieldSnapshot {
        after: " ".into(),
        ..field("Please sign the")
    };
    suggest_field(&mut engine, snapshot, " contract");
    let out = engine.handle(Event::Accept);
    assert!(out.contains(&Action::Insert(" contract".into())), "{out:?}");

    let mut engine = Engine::new(spaced());
    suggest(&mut engine, "Please sign the", " contract");
    engine.handle(Event::Accept);
    let out = engine.handle(Event::Field(Some(field("Please sign the contract "))));
    assert!(
        !out.iter().any(|a| matches!(a, Action::CancelCompletion)),
        "{out:?}"
    );
}

#[test]
fn word_accepts_keep_the_rest_without_any_model_work() {
    let mut engine = Engine::new(Config::default());
    suggest(
        &mut engine,
        "Please sign the",
        " contract by Friday afternoon.",
    );
    let mut typed = String::from("Please sign the");
    for (word, rest) in [
        (" contract", " by Friday afternoon."),
        (" by", " Friday afternoon."),
        (" Friday", " afternoon."),
    ] {
        let out = engine.handle(Event::AcceptWord);
        assert_eq!(out[0], Action::Insert(word.into()));
        assert!(
            matches!(&out[1], Action::Show { cuts, .. } if cuts[0] == rest),
            "{out:?}"
        );
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(no_model_work(&out), "{out:?}");
        typed.push_str(word);
        let out = engine.handle(Event::Field(Some(field(&typed))));
        assert!(only_shows(&out), "{out:?}");
        assert_eq!(engine.suggestion(), Some(rest));
    }
    let out = engine.handle(Event::DebounceElapsed(0));
    assert!(out.is_empty(), "{out:?}");
}

fn racing_engine() -> Engine {
    Engine::new(Config {
        accept_race_ms: 1_000,
        ..Config::default()
    })
}

#[test]
fn an_accept_right_after_the_suggestion_appears_is_refused_until_the_race_window_passes() {
    let later = Instant::now() + Duration::from_secs(5);
    assert!(!Engine::new(Config::default()).can_accept(later, false));

    let mut open = Engine::new(Config {
        accept_race_ms: 0,
        ..Config::default()
    });
    suggest(&mut open, "Please sign the", " contract by Friday.");
    assert!(open.can_accept(Instant::now(), false));

    let mut engine = racing_engine();
    suggest(&mut engine, "Please sign the", " contract by Friday.");
    assert!(!engine.can_accept(Instant::now(), false));
    assert!(!engine.can_accept(Instant::now(), true));
    assert!(engine.can_accept(later, false));
    engine.handle(Event::Field(Some(field("Please sign the con"))));
    assert!(!engine.can_accept(Instant::now(), false));
    assert!(engine.can_accept(later, false));

    let mut engine = racing_engine();
    suggest(&mut engine, "Please sign the", " contract by Friday.");
    engine.handle(Event::AcceptWord);
    assert!(engine.can_accept(Instant::now(), false));
}

#[test]
fn caret_keys_only_accept_at_the_end_of_the_text() {
    for (after, at_end) in [
        ("", true),
        ("\r\n  ", true),
        ("\nSecond line", false),
        ("\n\n  x", false),
    ] {
        let mut engine = Engine::new(Config {
            accept_race_ms: 0,
            ..Config::default()
        });
        let mut inner = field("Please sign the");
        inner.after = after.into();
        let out = engine.handle(Event::Field(Some(inner)));
        let Some(Action::ScheduleDebounce { generation, .. }) = out.last().cloned() else {
            panic!("{out:?}")
        };
        engine.handle(Event::DebounceElapsed(generation));
        engine.handle(Event::Completed {
            generation,
            result: Ok(completion(" contract")),
        });
        assert_eq!(engine.suggestion(), Some(" contract"), "{after:?}");
        assert!(engine.can_accept(Instant::now(), false), "{after:?}");
        assert_eq!(engine.can_accept(Instant::now(), true), at_end, "{after:?}");
    }
    let mut engine = Engine::new(Config {
        accept_race_ms: 0,
        ..Config::default()
    });
    let mut moved = field("Please sign th");
    moved.after = " by Friday".into();
    let out = engine.handle(Event::Field(Some(moved.clone())));
    assert!(
        !out.iter()
            .any(|a| matches!(a, Action::ScheduleDebounce { .. }))
    );
    moved.before = "Please sign the".into();
    let out = engine.handle(Event::Field(Some(moved)));
    let Some(Action::ScheduleDebounce { generation, .. }) = out.last().cloned() else {
        panic!("{out:?}")
    };
    engine.handle(Event::DebounceElapsed(generation));
    engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" contract")),
    });
    engine.handle(Event::Drawn(Drawn::Shown(0)));
    assert_eq!(engine.suggestion(), Some(" contract"));
    assert!(engine.can_accept(Instant::now(), false));
    assert!(!engine.can_accept(Instant::now(), true));
    let out = engine.handle(Event::Accept);
    assert!(out.contains(&Action::Insert(" contract".into())), "{out:?}");
    assert!(
        !out.iter()
            .any(|a| matches!(a, Action::ScheduleDebounce { .. }))
    );
}

fn tab(span: TabAccepts) -> Config {
    Config {
        tab_accepts: span,
        ..Config::default()
    }
}

#[test]
fn tab_takes_a_phrase_or_everything_as_configured_and_word_keys_ignore_the_setting() {
    let text = " contract, please sign it by Friday.";
    let cases = [
        (TabAccepts::Phrase, Event::Accept, " contract,"),
        (TabAccepts::All, Event::Accept, text),
        (TabAccepts::Phrase, Event::AcceptWord, " contract,"),
        (TabAccepts::All, Event::AcceptWord, " contract,"),
    ];
    for (span, event, expected) in cases {
        let inserted = accepted_insert(tab(span), "Please sign the", text, event.clone());
        assert_eq!(inserted, expected, "{span:?} {event:?}");
    }
    for span in [TabAccepts::Phrase, TabAccepts::All] {
        let inserted = accepted_insert(
            tab(span),
            "Please sign the",
            " form by Friday",
            Event::Accept,
        );
        assert_eq!(inserted, " form by Friday", "{span:?}");
    }
}

#[test]
fn a_phrase_accept_keeps_the_rest_showing_so_the_next_tab_continues_without_model_work() {
    let mut engine = Engine::new(tab(TabAccepts::Phrase));
    suggest(
        &mut engine,
        "Please sign the",
        " contract, send it by Friday; thanks.",
    );
    let mut typed = String::from("Please sign the");
    for (phrase, rest) in [
        (" contract,", " send it by Friday; thanks."),
        (" send it by Friday;", " thanks."),
    ] {
        let out = engine.handle(Event::Accept);
        assert_eq!(out[0], Action::Insert(phrase.into()));
        assert!(
            matches!(&out[1], Action::Show { cuts, .. } if cuts[0] == rest),
            "{out:?}"
        );
        assert!(no_model_work(&out), "{out:?}");
        typed.push_str(phrase);
        let out = engine.handle(Event::Field(Some(field(&typed))));
        assert!(only_shows(&out), "{out:?}");
        assert_eq!(engine.suggestion(), Some(rest));
    }
    let out = engine.handle(Event::Accept);
    assert_eq!(out[0], Action::Insert(" thanks.".into()));
    assert_eq!(engine.suggestion(), None);
}

#[test]
fn the_last_phrase_gets_the_smart_space_and_the_stats_count_every_tab() {
    let mut engine = Engine::new(Config {
        smart_space: true,
        ..tab(TabAccepts::Phrase)
    });
    suggest(&mut engine, "Please sign the", " contract, now");
    let out = engine.handle(Event::Accept);
    assert_eq!(out[0], Action::Insert(" contract,".into()));
    engine.handle(Event::Field(Some(field("Please sign the contract,"))));
    let out = engine.handle(Event::Accept);
    assert_eq!(out[0], Action::Insert(" now ".into()));
    let counts = engine.counts();
    assert_eq!((counts.accepted, counts.accepted_words), (2, 0));
}

fn placement_of(out: &[Action]) -> Option<Placement> {
    out.iter().find_map(|action| match action {
        Action::Show { placement, .. } => Some(*placement),
        _ => None,
    })
}

#[test]
fn a_failed_insert_drops_what_is_pending_so_no_stale_remainder_is_inserted() {
    let mut engine = Engine::new(tab(TabAccepts::Phrase));
    suggest(
        &mut engine,
        "Please sign the",
        " contract, send it by Friday; thanks.",
    );
    let out = engine.handle(Event::Accept);
    assert_eq!(out[0], Action::Insert(" contract,".into()));
    let out = engine.handle(Event::InsertFailed);
    assert!(out.contains(&Action::Hide), "{out:?}");
    assert!(no_model_work(&out), "{out:?}");
    assert_eq!(engine.suggestion(), None);
    let out = engine.handle(Event::Accept);
    assert!(out.is_empty(), "{out:?}");
    let out = engine.handle(Event::Field(Some(field("Please sign the"))));
    assert_eq!(engine.suggestion(), None, "{out:?}");
    assert!(
        !out.iter().any(|a| matches!(a, Action::Insert(_))),
        "{out:?}"
    );
}

#[test]
fn when_the_second_of_two_quick_tabs_is_dropped_the_third_never_inserts_out_of_order() {
    let mut engine = Engine::new(tab(TabAccepts::Phrase));
    suggest(
        &mut engine,
        "Please sign the",
        " contract, send it by Friday; thanks.",
    );
    assert_eq!(
        engine.handle(Event::Accept)[0],
        Action::Insert(" contract,".into())
    );
    assert_eq!(
        engine.handle(Event::Accept)[0],
        Action::Insert(" send it by Friday;".into())
    );
    engine.handle(Event::InsertFailed);
    engine.handle(Event::Field(Some(field("Please sign the contract,"))));
    assert_eq!(engine.suggestion(), None);
    let out = engine.handle(Event::Accept);
    assert!(
        !out.iter().any(|a| matches!(a, Action::Insert(_))),
        "{out:?}"
    );
}

#[test]
fn the_remainder_waits_below_the_caret_until_the_inserted_text_lands() {
    let mut engine = Engine::new(tab(TabAccepts::Phrase));
    suggest(&mut engine, "Please sign the", " contract, send it.");
    let out = engine.handle(Event::Accept);
    assert!(
        matches!(placement_of(&out), Some(Placement::BelowCaret(_))),
        "{out:?}"
    );
    let out = engine.handle(Event::Field(Some(field("Please sign the contract,"))));
    assert!(
        matches!(placement_of(&out), Some(Placement::Inline(_))),
        "{out:?}"
    );
    assert_eq!(engine.suggestion(), Some(" send it."));
}
