use super::*;
use crate::{Rgb, TextStyle};

const INK: Rgb = Rgb(0x20_2124);
const GREY: Rgb = Rgb(0xA6_A6A6);
const TYPED: &str = "Hi Sarah, they look good to";

fn with_ghost(after: &str) -> FieldSnapshot {
    FieldSnapshot {
        after: after.into(),
        style: TextStyle {
            color: Some(INK),
            ..Default::default()
        },
        after_color: Some(GREY),
        ..field(TYPED)
    }
}

fn clear() -> FieldSnapshot {
    FieldSnapshot {
        style: TextStyle {
            color: Some(INK),
            ..Default::default()
        },
        ..field(TYPED)
    }
}

#[test]
fn stays_quiet_while_another_tool_shows_grey_text() {
    for ghost in [" and send it back by Friday.", ".", "?"] {
        let mut engine = Engine::new(Config::default());
        let out = engine.handle(Event::Field(Some(with_ghost(ghost))));
        assert!(kinds(&out).is_empty(), "{ghost:?}: {out:?}");
        assert!(engine.handle(Event::Trigger).is_empty(), "{ghost:?}");
        assert!(!engine.is_visible(), "{ghost:?}");
    }
}

#[test]
fn hides_and_lets_go_of_tab_when_another_tool_starts_showing() {
    let mut engine = Engine::new(Config::default());
    suggest_field(&mut engine, clear(), " me know.");
    assert!(engine.is_visible());
    let out = engine.handle(Event::Field(Some(with_ghost("."))));
    assert_eq!(out, vec![Action::Hide, Action::DisarmKeys]);
    assert!(!engine.is_visible());
}

#[test]
fn suggests_again_once_the_other_tool_is_gone() {
    let mut engine = Engine::new(Config::default());
    engine.handle(Event::Field(Some(with_ghost("."))));
    let out = engine.handle(Event::Field(Some(clear())));
    assert!(
        matches!(out.last(), Some(Action::ScheduleDebounce { .. })),
        "{out:?}"
    );
}
