use pith_core::{
    AFTER_CHARS, Config, FieldParts, FieldSnapshot, LINE_BREAKS, Rect, Rgb, Surrounding, TextStyle,
    has_text_after, is_redacted, place,
};

use crate::field::Reading;

const CARET_WIDTH: i32 = 1;
pub const TEAR_RETRIES: usize = 2;
const ASTRAL_FILLER: char = '\u{feff}';
const FIRST_ASTRAL: char = '\u{10000}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Password,
    Terminal,
    Other,
}

pub trait Focused {
    fn id(&self) -> u64;
    fn app(&self) -> Option<String>;
    fn pid(&self) -> u32;
    fn role(&self) -> Role;
    fn position(&self) -> Option<(i32, i32)>;
    fn position_without_text(&self) -> Option<(i32, i32)> {
        self.position()
    }
    fn text(&self, start: i32, end: i32) -> Option<String>;
    fn glyph(&self, offset: i32) -> Option<Rect>;
    fn element(&self) -> Option<Rect>;
    fn has_selection(&self) -> bool;
    fn composing(&self) -> bool {
        false
    }
    fn style(&self, caret: i32) -> TextStyle;
    fn after_color(&self, _caret: i32) -> Option<Rgb> {
        None
    }
    fn window_title(&self) -> String;
}

struct View {
    caret: i32,
    count: i32,
    surrounding: Option<Surrounding>,
}

pub fn without_astral_fillers(text: &str) -> String {
    let mut previous = None;
    text.chars()
        .filter(|&c| {
            let filler = c == ASTRAL_FILLER && previous.is_some_and(|p| p >= FIRST_ASTRAL);
            previous = Some(c);
            !filler
        })
        .collect()
}

pub fn around_bounds(caret: i32, count: i32, lookback: usize) -> (i32, i32) {
    let start = caret
        .saturating_sub(i32::try_from(lookback).unwrap_or(i32::MAX))
        .max(0);
    let end = caret
        .saturating_add(i32::try_from(AFTER_CHARS).unwrap_or(i32::MAX))
        .min(count);
    (start, end)
}

pub fn trailing_edge(glyph: Rect) -> Rect {
    Rect {
        x: glyph.x.saturating_add(glyph.width),
        width: CARET_WIDTH,
        ..glyph
    }
}

pub fn leading_edge(glyph: Rect) -> Rect {
    Rect {
        width: CARET_WIDTH,
        ..glyph
    }
}

fn around_caret(
    field: &impl Focused,
    caret: i32,
    count: i32,
    lookback: usize,
) -> Option<(Surrounding, Option<(i32, i32)>)> {
    let (start, end) = around_bounds(caret, count, lookback);
    let surrounding = Surrounding {
        before: without_astral_fillers(&field.text(start, caret)?),
        after: without_astral_fillers(&field.text(caret, end)?),
    };
    Some((surrounding, field.position()))
}

fn position_of(field: &impl Focused, redacted: bool) -> Option<(i32, i32)> {
    let (caret, count) = if redacted {
        field.position_without_text()
    } else {
        field.position()
    }
    .filter(|(caret, count)| *caret >= 0 && *count >= 0)?;
    Some((caret.min(count), count))
}

fn view(field: &impl Focused, redacted: bool, lookback: usize) -> Option<View> {
    let (mut caret, mut count) = position_of(field, redacted)?;
    if redacted {
        return Some(View {
            caret,
            count,
            surrounding: None,
        });
    }
    let mut retries = 0;
    loop {
        let (surrounding, settled) = around_caret(field, caret, count, lookback)?;
        if settled.is_some_and(|(settled, _)| settled.min(count) == caret) {
            return Some(View {
                caret,
                count,
                surrounding: Some(surrounding),
            });
        }
        if retries == TEAR_RETRIES {
            return None;
        }
        retries += 1;
        (caret, count) = position_of(field, redacted)?;
    }
}

pub fn caret_rect(
    field: &impl Focused,
    caret: i32,
    count: i32,
    previous_breaks_line: bool,
) -> Option<Rect> {
    if caret > 0
        && !previous_breaks_line
        && let Some(last) = field.glyph(caret - 1)
    {
        return Some(trailing_edge(last));
    }
    if caret < count {
        return field.glyph(caret).map(leading_edge);
    }
    None
}

pub fn is_readable(field: &impl Focused, config: &Config) -> bool {
    let is_password = field.role() == Role::Password;
    field
        .app()
        .is_some_and(|app| !is_redacted(config, Some(&app), is_password))
}

pub fn read_focused(
    field: &impl Focused,
    config: &Config,
    works: &[Rect],
    own_pid: u32,
) -> Reading {
    let role = field.role();
    if !matches!(role, Role::Text | Role::Password) || field.pid() == own_pid {
        return Reading::Nothing;
    }
    let Some(app) = field.app() else {
        return Reading::Nothing;
    };
    let is_password = role == Role::Password;
    let redacted = is_redacted(config, Some(&app), is_password);
    let Some(view) = view(field, redacted, config.lookback_chars()) else {
        return Reading::Nothing;
    };
    let previous_breaks_line = view
        .surrounding
        .as_ref()
        .is_some_and(|text| text.before.ends_with(LINE_BREAKS));
    let rect = caret_rect(field, view.caret, view.count, previous_breaks_line);
    let element = field.element();
    let ahead = view
        .surrounding
        .as_ref()
        .filter(|text| has_text_after(&text.after))
        .and_then(|_| field.after_color(view.caret));
    let anchor = rect.is_none().then_some(element).flatten();
    let window_title = if redacted {
        String::new()
    } else {
        field.window_title()
    };
    let snapshot = FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: field.id(),
            app: Some(app),
            window_title,
            surrounding: view.surrounding,
            has_selection: field.has_selection(),
            is_password,
            composing: field.composing(),
            private_window: false,
            language: None,
            placement: place(rect, anchor, works),
            style: field.style(view.caret),
            after_color: ahead,
            nearby: Vec::new(),
        },
    );
    Reading::Field(Box::new(snapshot), element)
}
