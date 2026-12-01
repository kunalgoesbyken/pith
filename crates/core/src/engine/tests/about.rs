use std::sync::Arc;

use super::*;
use crate::{Profile, SignOff};

const BODY: &str = "Hi Priya, the contract looks good and I will sign it on Friday.\n\n";

fn enabled() -> Config {
    Config {
        about_you: true,
        apps: &crate::apps::TESTED,
        ..Config::default()
    }
}

fn snapshot(id: u64, before: &str) -> FieldSnapshot {
    FieldSnapshot {
        field_id: id,
        ..field(before)
    }
}

fn type_text(engine: &mut Engine, id: u64, from: &str, text: &str) -> Vec<Action> {
    let mut so_far = from.to_string();
    let mut out = Vec::new();
    for c in text.chars() {
        so_far.push(c);
        out.extend(engine.handle(Event::Field(Some(snapshot(id, &so_far)))));
    }
    out
}

fn noticed(out: &[Action]) -> Vec<String> {
    out.iter()
        .filter_map(|action| match action {
            Action::Noticed(sign_off) => Some(sign_off.line()),
            _ => None,
        })
        .collect()
}

fn message(engine: &mut Engine, id: u64, text: &str) -> Vec<String> {
    let mut out = type_text(engine, id, "", text);
    out.extend(engine.handle(Event::Field(None)));
    noticed(&out)
}

#[test]
fn a_sign_off_typed_in_three_messages_is_noticed_once() {
    let mut engine = Engine::new(enabled());
    let text = format!("{BODY}Best,\nKunal");
    assert!(message(&mut engine, 1, &text).is_empty());
    assert!(message(&mut engine, 2, &text).is_empty());
    assert_eq!(
        message(&mut engine, 3, &text),
        ["Sign-off: Best, Kunal".to_string()]
    );
    assert!(message(&mut engine, 4, &text).is_empty());
}

#[test]
fn a_cleared_field_ends_the_message_the_same_way_as_a_lost_field() {
    let mut engine = Engine::new(enabled());
    let text = format!("{BODY}Thanks,\nKunal");
    let mut seen = Vec::new();
    for _ in 0..3 {
        let mut out = type_text(&mut engine, 1, "", &text);
        out.extend(engine.handle(Event::Field(Some(snapshot(1, "")))));
        seen.extend(noticed(&out));
    }
    assert_eq!(seen, ["Sign-off: Thanks, Kunal".to_string()]);
}

#[test]
fn only_text_the_user_typed_counts() {
    let text = format!("{BODY}Best,\nKunal");
    let mut engine = Engine::new(enabled());
    for id in 1..=3 {
        engine.handle(Event::Field(Some(snapshot(id, &text))));
        let out = engine.handle(Event::Field(None));
        assert!(noticed(&out).is_empty());
    }
    let mut engine = Engine::new(enabled());
    for id in 1..=3 {
        engine.handle(Event::Field(Some(snapshot(id, BODY))));
        let out = engine.handle(Event::Field(Some(snapshot(id, &text))));
        assert!(noticed(&out).is_empty());
        let out = engine.handle(Event::Field(None));
        assert!(noticed(&out).is_empty());
    }
}

#[test]
fn different_names_and_trailing_text_are_not_noticed_but_a_trailing_newline_is_ignored() {
    let mut engine = Engine::new(enabled());
    assert!(message(&mut engine, 1, &format!("{BODY}Best,\nKunal")).is_empty());
    assert!(message(&mut engine, 2, &format!("{BODY}Best,\nKunal")).is_empty());
    assert!(message(&mut engine, 3, &format!("{BODY}Best,\nPriya")).is_empty());
    assert!(message(&mut engine, 4, &format!("{BODY}Best,\nKunal\nP.S. see you")).is_empty());
    assert_eq!(
        message(&mut engine, 5, &format!("{BODY}Best,\nKunal\n")),
        ["Sign-off: Best, Kunal".to_string()]
    );
}

#[test]
fn backspacing_through_a_wrong_name_counts_the_name_left_standing() {
    let mut engine = Engine::new(enabled());
    let mut seen = Vec::new();
    for id in 1..=3 {
        let mut out = type_text(&mut engine, id, "", &format!("{BODY}Best,\nKunax"));
        let kept = format!("{BODY}Best,\nKuna");
        out.extend(engine.handle(Event::Field(Some(snapshot(id, &kept)))));
        out.extend(type_text(&mut engine, id, &kept, "l"));
        out.extend(engine.handle(Event::Field(None)));
        seen.extend(noticed(&out));
    }
    assert_eq!(seen, ["Sign-off: Best, Kunal".to_string()]);
}

#[test]
fn nothing_is_noticed_when_off_for_password_fields_blocked_apps_or_a_saved_sign_off() {
    let text = format!("{BODY}Best,\nKunal");
    let run = |engine: &mut Engine, secret: bool| {
        let mut seen = Vec::new();
        for id in 1..=3 {
            let mut so_far = String::new();
            let mut out = Vec::new();
            for c in text.chars() {
                so_far.push(c);
                let snap = FieldSnapshot {
                    is_password: secret,
                    ..snapshot(id, &so_far)
                };
                out.extend(engine.handle(Event::Field(Some(snap))));
            }
            out.extend(engine.handle(Event::Field(None)));
            seen.extend(noticed(&out));
        }
        seen
    };
    let off = Config {
        about_you: false,
        ..enabled()
    };
    assert!(run(&mut Engine::new(off), false).is_empty());
    assert!(run(&mut Engine::new(enabled()), true).is_empty());
    let blocked = Config {
        blocked_apps: vec!["notepad".into()],
        ..enabled()
    };
    assert!(run(&mut Engine::new(blocked), false).is_empty());
    let mut saved = Engine::new(enabled());
    saved.handle(Event::About(Arc::new(Profile::new(vec![
        SignOff::new("Best", "Kunal").unwrap().line(),
    ]))));
    assert!(run(&mut saved, false).is_empty());
}

#[test]
fn changing_the_profile_hides_a_suggestion_built_from_the_old_one() {
    let mut engine = Engine::new(enabled());
    suggest(
        &mut engine,
        "Please ask my manager Priya about the",
        " offsite",
    );
    assert!(engine.suggestion().is_some());
    let same = engine.handle(Event::About(Arc::default()));
    assert!(same.is_empty());
    assert!(engine.suggestion().is_some());
    let out = engine.handle(Event::About(Arc::new(Profile::new(vec!["a fact".into()]))));
    assert!(
        out.iter().any(|action| matches!(action, Action::Hide)),
        "{out:?}"
    );
    assert!(engine.suggestion().is_none());
}

#[test]
fn a_trailing_period_after_the_typed_name_is_not_noticed_as_part_of_it() {
    let mut engine = Engine::new(enabled());
    let text = format!("{BODY}Thanks,\nKunal.");
    let mut seen = Vec::new();
    for id in 1..=3 {
        seen.extend(message(&mut engine, id, &text));
    }
    assert_eq!(seen, ["Sign-off: Thanks, Kunal".to_string()]);
}

fn accepted_message(engine: &mut Engine, id: u64, typed: &str, accepted: &str) -> Vec<String> {
    let (head, _) = typed.split_at(typed.len() - 1);
    let mut out = type_text(engine, id, "", head);
    suggest_field(engine, snapshot(id, typed), accepted);
    out.extend(engine.handle(Event::Accept));
    let landed = format!("{typed}{accepted}");
    out.extend(engine.handle(Event::Field(Some(snapshot(id, &landed)))));
    out.extend(engine.handle(Event::Field(None)));
    noticed(&out)
}

#[test]
fn a_name_finished_with_tab_does_not_count_as_typed() {
    let typed = format!("{BODY}Best,\nKu");
    for accepted in ["nal", "nal\n\nSent from my phone"] {
        let mut engine = Engine::new(enabled());
        for id in 1..=4 {
            assert!(
                accepted_message(&mut engine, id, &typed, accepted).is_empty(),
                "{accepted:?}"
            );
        }
    }
}

#[test]
fn tab_in_one_field_does_not_hide_typing_in_the_next() {
    let mut engine = Engine::new(enabled());
    let typed = format!("{BODY}Best,\nKu");
    assert!(accepted_message(&mut engine, 1, &typed, "nal").is_empty());
    let text = format!("{BODY}Best,\nKunal");
    assert!(message(&mut engine, 2, &text).is_empty());
    assert!(message(&mut engine, 3, &text).is_empty());
    assert_eq!(
        message(&mut engine, 4, &text),
        ["Sign-off: Best, Kunal".to_string()]
    );
}
