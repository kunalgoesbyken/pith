use super::nearby::{Nearby, RawCue};
use super::title;
use crate::config::Config;
use crate::render::color::Rgb;
use crate::render::placement::Placement;
use crate::style::Recipient;
use crate::text::suffix::After;
use crate::types::{FieldSnapshot, TextStyle};

pub const AFTER_CHARS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surrounding {
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct FieldParts {
    pub field_id: u64,
    pub app: Option<String>,
    pub window_title: String,
    pub surrounding: Option<Surrounding>,
    pub has_selection: bool,
    pub is_password: bool,
    pub composing: bool,
    pub private_window: bool,
    pub language: Option<String>,
    pub placement: Option<Placement>,
    pub style: TextStyle,
    pub after_color: Option<Rgb>,
    pub nearby: Vec<RawCue>,
}

pub fn is_redacted(config: &Config, app: Option<&str>, is_password: bool) -> bool {
    is_password || app.is_none_or(|name| config.is_blocked(name))
}

const NO_BREAK_SPACE: char = '\u{a0}';

pub fn normalize(text: String) -> String {
    if text.contains(['\r', NO_BREAK_SPACE]) {
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace(NO_BREAK_SPACE, " ")
    } else {
        text
    }
}

impl FieldSnapshot {
    pub fn from_parts(config: &Config, parts: FieldParts) -> Self {
        let redacted = is_redacted(config, parts.app.as_deref(), parts.is_password);
        let surrounding = match parts.surrounding {
            Some(text) if !redacted => text,
            _ => Surrounding::default(),
        };
        let before = normalize(surrounding.before);
        let window_title = if redacted {
            String::new()
        } else {
            title::clean(&parts.window_title, &before)
        };
        let window_key = if redacted {
            String::new()
        } else {
            title::key(&parts.window_title)
        };
        let full_title = if redacted {
            String::new()
        } else {
            title::whole(&parts.window_title)
        };
        let nearby = if redacted || !config.uses_nearby() {
            Nearby::default()
        } else {
            Nearby::shape(parts.nearby, &parts.window_title, &before)
        };
        let chat_with = if redacted || !config.uses_people() {
            None
        } else {
            Recipient::from_title(&parts.window_title)
        };
        Self {
            field_id: parts.field_id,
            app: parts.app.unwrap_or_default(),
            window_title,
            window_key,
            full_title,
            before,
            after: After::new(normalize(surrounding.after)),
            has_selection: parts.has_selection,
            is_password: parts.is_password,
            composing: parts.composing,
            private_window: parts.private_window || config.is_private_window(&parts.window_title),
            language: parts.language,
            placement: parts.placement,
            style: parts.style,
            after_color: parts.after_color,
            nearby,
            chat_with,
            bounds: None,
            tab_moves_on: false,
            single_line: false,
            caret_moves: 0,
            typed_here: false,
            arriving: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldKey {
    pub(crate) id: u64,
    app: String,
}

impl FieldKey {
    pub(crate) fn of(field: &FieldSnapshot) -> Self {
        Self {
            id: field.field_id,
            app: field.app.clone(),
        }
    }

    pub(crate) fn matches(&self, field: &FieldSnapshot) -> bool {
        self.id == field.field_id && self.app == field.app
    }
}
