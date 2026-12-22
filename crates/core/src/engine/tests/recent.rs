use std::time::Instant;

use super::*;
use crate::Glimpse;

const CALENDAR: &str =
    "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team.";
const BEFORE: &str = "Hi Priya, can we confirm the offsite kickoff on";

fn enabled() -> Config {
    Config {
        recent_work: true,
        apps: &crate::apps::TESTED,
        ..Config::default()
    }
}

fn glimpse(app: &str) -> Event {
    Event::Seen(Glimpse {
        app: app.into(),
        title: "Calendar - Google Chrome".into(),
        text: CALENDAR.into(),
        at: Instant::now(),
        window: 0,
    })
}

fn request_prompt(engine: &mut Engine) -> (u64, String) {
    let out = engine.handle(Event::Field(Some(field(BEFORE))));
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
fn a_recent_window_reaches_the_prompt_and_the_shown_suggestion_names_it() {
    let mut engine = Engine::new(enabled());
    engine.handle(glimpse("chrome"));
    let (generation, prompt) = request_prompt(&mut engine);
    assert!(prompt.contains(CALENDAR), "{prompt}");
    let out = engine.handle(Event::Completed {
        generation,
        result: Ok(completion(" Thursday at 3 pm")),
    });
    let Some(Action::Show { source, .. }) = out.first() else {
        panic!("{out:?}")
    };
    let source = source.as_ref().unwrap();
    assert_eq!(source.label, "from Chrome: Calendar");
    assert_eq!(source.item, None);
}

#[test]
fn nothing_is_kept_when_off_blocked_wiped_paused_or_remote() {
    let mut off = Engine::new(Config {
        recent_work: false,
        ..enabled()
    });
    off.handle(glimpse("chrome"));
    assert!(off.recent().is_empty());
    assert!(!request_prompt(&mut off).1.contains(CALENDAR));

    let mut wiped = Engine::new(enabled());
    wiped.handle(glimpse("chrome"));
    assert!(!wiped.recent().is_empty());
    wiped.handle(Event::Wipe);
    assert!(wiped.recent().is_empty());
    assert!(!request_prompt(&mut wiped).1.contains(CALENDAR));

    let mut blocked = Engine::new(enabled());
    blocked.handle(glimpse("chrome"));
    blocked.handle(Event::SetConfig(Box::new(Config {
        blocked_apps: vec!["chrome".into()],
        ..enabled()
    })));
    assert!(blocked.recent().is_empty());

    for off in [
        Config {
            enabled: false,
            ..enabled()
        },
        Config {
            recent_work: false,
            ..enabled()
        },
        Config {
            remote_url: Some("https://example.com".into()),
            ..enabled()
        },
    ] {
        let mut engine = Engine::new(enabled());
        engine.handle(glimpse("chrome"));
        engine.handle(Event::SetConfig(Box::new(off)));
        assert!(engine.recent().is_empty());
    }
}

#[test]
fn stale_entries_are_dropped_on_demand() {
    let mut engine = Engine::new(enabled());
    engine.handle(glimpse("chrome"));
    assert!(!engine.forget_stale(Instant::now()));
    assert!(
        engine.forget_stale(Instant::now() + crate::WINDOW + std::time::Duration::from_secs(1))
    );
    assert!(engine.recent().is_empty());
}
