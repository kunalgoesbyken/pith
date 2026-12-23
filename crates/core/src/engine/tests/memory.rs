use std::sync::Arc;
use std::time::Instant;

use super::*;
use crate::memory::{Embed, Item, Kind};
use crate::{Glimpse, Memory, Note, Remembered};

const SENTENCE: &str = "I will send the revised budget to Priya on Friday. ";
const FLIGHT: &str = "My flight to Lisbon departs on Monday at a quarter to nine.";
const ASK: &str = "Do you remember when my Lisbon flight departs on Monday at";

fn enabled() -> Config {
    Config {
        long_memory: true,
        apps: &crate::apps::TESTED,
        ..Config::default()
    }
}

fn snapshot(id: u64, before: &str) -> FieldSnapshot {
    FieldSnapshot {
        field_id: id,
        window_key: "Re: Q3 offsite".into(),
        ..field(before)
    }
}

fn type_in(engine: &mut Engine, shape: FieldSnapshot, from: &str, text: &str) -> Vec<Note> {
    let mut so_far = from.to_string();
    let mut notes = Vec::new();
    let start = FieldSnapshot {
        before: so_far.clone(),
        ..shape.clone()
    };
    engine.handle(Event::Field(Some(start)));
    for c in text.chars() {
        so_far.push(c);
        let typed = FieldSnapshot {
            before: so_far.clone(),
            ..shape.clone()
        };
        notes.extend(remembered(&engine.handle(Event::Field(Some(typed)))));
    }
    notes
}

fn remembered(out: &[Action]) -> Vec<Note> {
    out.iter()
        .filter_map(|action| match action {
            Action::Remember(notes) => Some(notes.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn texts(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.text.as_str()).collect()
}

#[test]
fn a_sentence_typed_by_hand_is_remembered_with_its_app_and_window() {
    let mut engine = Engine::new(enabled());
    let notes = type_in(&mut engine, snapshot(1, ""), "", SENTENCE);
    assert_eq!(texts(&notes), [SENTENCE.trim()]);
    assert_eq!(notes[0].kind, Kind::Wrote);
    assert_eq!(notes[0].app, "notepad");
    assert_eq!(notes[0].title, "Re: Q3 offsite");
}

#[test]
fn pasted_or_half_typed_sentences_are_not_remembered() {
    let mut engine = Engine::new(enabled());
    let pasted = format!("{SENTENCE}Next one starts here and goes on");
    let out = engine.handle(Event::Field(Some(snapshot(1, &pasted))));
    assert!(remembered(&out).is_empty());
    let more = type_in(&mut engine, snapshot(1, ""), &pasted, " and ends. ");
    assert!(more.is_empty());

    let mut engine = Engine::new(enabled());
    let start = "we were thinking about the venue and ";
    let notes = type_in(
        &mut engine,
        snapshot(2, ""),
        start,
        "the date. Then I wrote this whole sentence myself. ",
    );
    assert_eq!(texts(&notes), ["Then I wrote this whole sentence myself."]);
}

#[test]
fn a_chat_message_without_a_full_stop_is_remembered_when_the_box_is_cleared() {
    let mut engine = Engine::new(enabled());
    let message = "ok sounds good see you at five tomorrow";
    assert!(type_in(&mut engine, snapshot(1, ""), "", message).is_empty());
    let out = engine.handle(Event::Field(Some(snapshot(1, ""))));
    assert_eq!(texts(&remembered(&out)), [message]);
}

#[test]
fn nothing_typed_is_remembered_where_it_must_not_be() {
    let skipped = Config {
        memory_skip_apps: vec!["notepad".into()],
        ..enabled()
    };
    let remote = Config {
        remote_url: Some("https://example.com/v1".into()),
        ..enabled()
    };
    let off = Config {
        long_memory: false,
        ..enabled()
    };
    let blocked = Config {
        blocked_apps: vec!["notepad".into()],
        ..enabled()
    };
    for config in [skipped, remote, off, blocked] {
        let mut engine = Engine::new(config);
        assert!(type_in(&mut engine, snapshot(1, ""), "", SENTENCE).is_empty());
    }
    let shapes: [fn(&mut FieldSnapshot); 3] = [
        |f| f.is_password = true,
        |f| f.composing = true,
        |f| f.private_window = true,
    ];
    for change in shapes {
        let mut shape = snapshot(1, "");
        change(&mut shape);
        let mut engine = Engine::new(enabled());
        assert!(type_in(&mut engine, shape, "", SENTENCE).is_empty());
    }
}

#[test]
fn sentences_with_links_numbers_or_secrets_are_dropped_like_window_text() {
    for text in [
        "Please open https://example.com/reset today. ",
        "My card number is 4242 4242 4242 4242 so charge it. ",
        "The password for the wifi is on the fridge door. ",
        "Mail it to priya@example.com before the meeting. ",
    ] {
        let mut engine = Engine::new(enabled());
        assert!(
            type_in(&mut engine, snapshot(1, ""), "", text).is_empty(),
            "{text}"
        );
    }
}

fn glimpse(app: &str, title: &str, text: &str) -> Event {
    Event::Seen(Glimpse {
        app: app.into(),
        title: title.into(),
        text: text.into(),
        at: Instant::now(),
        window: 0,
    })
}

#[test]
fn window_text_becomes_a_few_seen_notes_unless_the_window_is_private_or_skipped() {
    let page = "Offsite kickoff on Thursday 14 March at 3 pm in Room B. \
        The catering quote for thirty people came to a fair price. \
        Please send the agenda to the whole team before Friday morning. \
        Flights to Lisbon leave every day of the week at eight. \
        Dinner is booked at the harbour restaurant for all of us.";
    let mut engine = Engine::new(enabled());
    let out = engine.handle(glimpse("chrome", "Calendar - Google Chrome", page));
    let notes = remembered(&out);
    assert_eq!(notes.len(), crate::memory::NOTES_PER_LOOK);
    assert!(
        notes
            .iter()
            .all(|n| n.kind == Kind::Saw && n.title == "Calendar")
    );
    for title in ["Sign in - Google Chrome", "New Tab - InPrivate"] {
        assert!(remembered(&engine.handle(glimpse("chrome", title, page))).is_empty());
    }
    let mut skipped = Engine::new(Config {
        memory_skip_apps: vec!["chrome".into()],
        ..enabled()
    });
    assert!(remembered(&skipped.handle(glimpse("chrome", "Calendar", page))).is_empty());
    let mut off = Engine::new(Config {
        long_memory: false,
        ..enabled()
    });
    assert!(remembered(&off.handle(glimpse("chrome", "Calendar", page))).is_empty());
}

fn memory_with(text: &str) -> Arc<Memory> {
    let item = Item {
        kind: Kind::Wrote,
        text: text.into(),
        app: "outlook".into(),
        title: "Re: Q3 offsite".into(),
        full_title: String::new(),
        at: crate::memory::unix_now(),
    };
    Arc::new(Memory::default().sync(&[item]))
}

fn request_prompt(engine: &mut Engine, before: &str) -> (u64, String) {
    let out = engine.handle(Event::Field(Some(field(before))));
    prompt_after(engine, out)
}

fn prompt_after(engine: &mut Engine, out: Vec<Action>) -> (u64, String) {
    let Some(Action::ScheduleDebounce { generation, .. }) = out.last().cloned() else {
        panic!("{out:?}")
    };
    let out = engine.handle(Event::DebounceElapsed(generation));
    let [Action::StartCompletion { request, .. }] = out.as_slice() else {
        panic!("{out:?}")
    };
    (generation, request.prompt.clone())
}

#[test]
fn a_remembered_sentence_reaches_the_prompt_and_the_suggestion_names_its_source() {
    let mut engine = Engine::new(enabled());
    engine.handle(Event::Memory(memory_with(FLIGHT)));
    let (generation, prompt) = request_prompt(&mut engine, ASK);
    assert!(prompt.contains(FLIGHT), "{prompt}");
    let out = engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" Monday at a quarter")),
    });
    let Some(Action::Show { source, .. }) = out.first() else {
        panic!("{out:?}")
    };
    let source = source.as_ref().unwrap();
    assert_eq!(source.label, "from Outlook: Re: Q3 offsite");
    assert_eq!(
        source.item,
        Some(Remembered {
            text: FLIGHT.into(),
            app: "outlook".into(),
            name: "Outlook".into(),
        })
    );
}

#[test]
fn forgetting_everything_hides_a_suggestion_that_is_showing_and_stops_using_it() {
    let mut engine = Engine::new(enabled());
    engine.handle(Event::Memory(memory_with(FLIGHT)));
    let (generation, _) = request_prompt(&mut engine, ASK);
    engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" Monday at a quarter")),
    });
    engine.handle(Event::Drawn(Drawn::Shown(0)));
    assert!(engine.suggestion().is_some());
    let out = engine.handle(Event::Memory(Arc::default()));
    assert!(out.contains(&Action::Hide), "{out:?}");
    assert!(engine.suggestion().is_none());
    let Some(Action::ScheduleDebounce { generation, .. }) = out.last().cloned() else {
        panic!("{out:?}")
    };
    let out = engine.handle(Event::DebounceElapsed(generation));
    let [Action::StartCompletion { request, .. }] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert!(!request.prompt.contains(FLIGHT));
}

#[test]
fn adding_a_memory_does_not_disturb_a_suggestion_that_is_showing() {
    let mut engine = Engine::new(enabled());
    let (generation, _) = request_prompt(&mut engine, ASK);
    engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" Monday")),
    });
    engine.handle(Event::Drawn(Drawn::Shown(0)));
    let out = engine.handle(Event::Memory(memory_with(FLIGHT)));
    assert!(out.is_empty());
    assert!(engine.suggestion().is_some());
}

struct Silent;

impl Embed for Silent {
    fn embed(&self, _: &str) -> Vec<f32> {
        vec![1.0]
    }
}

#[test]
fn a_memory_with_a_model_but_the_meaning_switch_off_uses_words_only() {
    let item = Item {
        kind: Kind::Wrote,
        text: FLIGHT.into(),
        app: "outlook".into(),
        title: String::new(),
        full_title: String::new(),
        at: crate::memory::unix_now(),
    };
    let memory = Arc::new(Memory::new(Some(Arc::new(Silent))).sync(&[item]));
    let mut engine = Engine::new(enabled());
    engine.handle(Event::Memory(memory));
    let unrelated = "Quick update for the team, the design review went well and we";
    assert!(!request_prompt(&mut engine, unrelated).1.contains(FLIGHT));
}

#[test]
fn a_short_accepted_suggestion_never_counts_as_written() {
    let mut engine = Engine::new(enabled());
    let start = "I will send the budget to ";
    let mut notes = type_in(
        &mut engine,
        snapshot(1, ""),
        "",
        "I will send the budget to",
    );
    suggest_field(&mut engine, snapshot(1, start), "Priya");
    notes.extend(remembered(&engine.handle(Event::Accept)));
    let landed = format!("{start}Priya");
    engine.handle(Event::Field(Some(snapshot(1, &landed))));
    notes.extend(type_in(
        &mut engine,
        snapshot(1, ""),
        &landed,
        " on Friday. ",
    ));
    assert!(notes.is_empty(), "{notes:?}");
    let next = type_in(
        &mut engine,
        snapshot(1, ""),
        &format!("{landed} on Friday. "),
        SENTENCE,
    );
    assert_eq!(texts(&next), [SENTENCE.trim()]);
}

#[test]
fn window_lines_with_emails_ids_or_codes_are_not_kept_but_clean_ones_are() {
    let page = "Write to priya.nair@example.com about the invoice before Friday. \
        Your Aadhaar number is 1234 5678 9012 and it is linked to this account. \
        Enter the code 482913 on the next screen to finish signing in today. \
        The offsite kickoff is on Thursday 14 March at 3 pm in Room B.";
    let mut engine = Engine::new(enabled());
    let out = engine.handle(glimpse("chrome", "Calendar - Google Chrome", page));
    let notes = remembered(&out);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].text.contains("offsite kickoff"));
}

#[test]
fn a_sentence_typed_in_one_app_survives_a_restart_and_helps_in_another() {
    let dir = std::env::temp_dir().join(format!("pith-memory-apps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("memory.bin");
    let mut writer = Engine::new(enabled());
    let in_teams = FieldSnapshot {
        app: "ms-teams".into(),
        window_key: "Chat | Priya".into(),
        window_title: "Chat | Priya".into(),
        ..snapshot(1, "")
    };
    let notes = type_in(&mut writer, in_teams, "", &format!("{FLIGHT} "));
    assert_eq!(texts(&notes), [FLIGHT]);
    let at = crate::memory::unix_now();
    let mut store =
        crate::MemoryStore::open(path.clone(), Box::new(crate::PlainVault), at).unwrap();
    assert!(store.add(notes, at));
    store.flush().unwrap();
    drop(store);
    let reopened = crate::MemoryStore::open(path, Box::new(crate::PlainVault), at + 10).unwrap();
    let mut reader = Engine::new(enabled());
    reader.handle(Event::Memory(Arc::new(
        Memory::default().sync(reopened.items()),
    )));
    let (generation, prompt) = request_prompt(&mut reader, ASK);
    assert!(prompt.contains(FLIGHT), "{prompt}");
    let out = reader.handle(Event::Completed {
        generation,
        result: Ok(completion(" Monday at a quarter")),
    });
    let Some(Action::Show { source, .. }) = out.first() else {
        panic!("{out:?}")
    };
    let source = source.as_ref().unwrap();
    assert_eq!(source.label, "from Teams: Chat | Priya");
    assert_eq!(
        source.item.as_ref().map(|item| item.app.as_str()),
        Some("ms-teams")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_app_marked_not_to_use_memory_gets_none_in_its_prompt_but_other_apps_do() {
    for (listed, used) in [
        ("notepad", false),
        ("NOTEPAD.EXE", false),
        ("outlook", true),
    ] {
        let mut engine = Engine::new(Config {
            memory_unused_apps: vec![listed.into()],
            ..enabled()
        });
        engine.handle(Event::Memory(memory_with(FLIGHT)));
        let (_, prompt) = request_prompt(&mut engine, ASK);
        assert_eq!(prompt.contains(FLIGHT), used, "{listed}");
    }
}

#[test]
fn switching_the_use_choice_changes_the_next_prompt_without_a_restart() {
    let mut engine = Engine::new(enabled());
    engine.handle(Event::Memory(memory_with(FLIGHT)));
    assert!(request_prompt(&mut engine, ASK).1.contains(FLIGHT));
    let out = engine.handle(Event::SetConfig(Box::new(Config {
        memory_unused_apps: vec!["notepad".into()],
        ..enabled()
    })));
    assert!(!prompt_after(&mut engine, out).1.contains(FLIGHT));
    let out = engine.handle(Event::SetConfig(Box::new(enabled())));
    assert!(prompt_after(&mut engine, out).1.contains(FLIGHT));
}

#[test]
fn an_app_marked_not_to_use_memory_is_still_remembered_from() {
    let page = "Offsite kickoff on Thursday 14 March at 3 pm in Room B. \
        The catering quote for thirty people came to a fair price. \
        Please send the agenda to the whole team before Friday morning. \
        Flights to Lisbon leave every day of the week at eight. \
        Dinner is booked at the harbour restaurant for all of us.";
    let config = Config {
        memory_unused_apps: vec!["notepad".into(), "chrome".into()],
        ..enabled()
    };
    let mut engine = Engine::new(config);
    let notes = type_in(&mut engine, snapshot(1, ""), "", SENTENCE);
    assert_eq!(texts(&notes), [SENTENCE.trim()]);
    let out = engine.handle(glimpse("chrome", "Calendar - Google Chrome", page));
    assert_eq!(remembered(&out).len(), crate::memory::NOTES_PER_LOOK);
}
