use pith_core::HISTORY_DAYS;

use super::super::action::Action;
use super::super::page::Page;
use super::FIELD_ID;
use crate::ui::{ChipState, Seam, Tone};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Facts,
    Paste,
    Search,
    Calendar,
    Hide,
}

const FACTS_HINT: &str = "I live in Bengaluru\nMy manager is Priya\nSign-off: Thanks, Kunal";
const PASTE_HINT: &str = "Paste the list here";
const HIDE_HINT: &str = "A word in the window title, like bank or payslip";
const CALENDAR_HINT: &str = "Path to a .ics file or folder, or a private https calendar link";

impl Field {
    pub fn id(self) -> i32 {
        FIELD_ID + self as i32
    }

    pub fn hint(self) -> Option<&'static str> {
        match self {
            Self::Facts => Some(FACTS_HINT),
            Self::Paste => Some(PASTE_HINT),
            Self::Search => None,
            Self::Calendar => Some(CALENDAR_HINT),
            Self::Hide => Some(HIDE_HINT),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Toggle,
    Segment(Seam),
    Button(Tone),
    Nav { first: bool, icon: char },
    Chip(ChipState),
    Field { field: Field, text: String },
    Slider { value: i32, low: i32, high: i32 },
    Tile(String),
    Strip([u64; HISTORY_DAYS]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Check,
    Radio { first: bool },
    Push,
    Slider,
    Label,
    Edit,
}

impl Face {
    pub fn class(&self) -> Class {
        match self {
            Self::Toggle => Class::Check,
            Self::Segment(seam) => Class::Radio {
                first: matches!(seam, Seam::First | Seam::Only),
            },
            Self::Nav { first, .. } => Class::Radio { first: *first },
            Self::Button(_) | Self::Chip(_) => Class::Push,
            Self::Slider { .. } => Class::Slider,
            Self::Field { .. } => Class::Edit,
            Self::Tile(_) | Self::Strip(_) => Class::Label,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub face: Face,
    pub label: String,
    pub name: String,
    pub checked: bool,
    pub enabled: bool,
    pub action: Action,
}

impl Item {
    fn new(face: Face, label: &str, name: &str, action: Action) -> Self {
        Self {
            face,
            label: label.to_string(),
            name: name.to_string(),
            checked: false,
            enabled: true,
            action,
        }
    }

    pub fn toggle(name: &str, on: bool, action: Action) -> Self {
        Self {
            checked: on,
            ..Self::new(Face::Toggle, "", name, action)
        }
    }

    pub fn button(label: &str, tone: Tone, action: Action) -> Self {
        Self::new(Face::Button(tone), label, label, action)
    }

    pub fn chip(name: &str, label: &str, state: ChipState, action: Action) -> Self {
        Self::new(Face::Chip(state), label, name, action)
    }

    pub fn field(name: &str, field: Field, text: &str) -> Self {
        let face = Face::Field {
            field,
            text: text.to_string(),
        };
        Self::new(face, "", name, Action::None)
    }

    pub fn slider(name: &str, (value, low, high): (i32, i32, i32), action: Action) -> Self {
        Self::new(Face::Slider { value, low, high }, "", name, action)
    }

    pub fn tile(name: &str, value: &str, caption: &str) -> Self {
        Self::new(Face::Tile(value.to_string()), caption, name, Action::None)
    }

    pub fn strip(name: &str, caption: &str, days: [u64; HISTORY_DAYS]) -> Self {
        Self::new(Face::Strip(days), caption, name, Action::None)
    }

    pub fn nav(page: Page, first: bool, selected: bool) -> Self {
        let face = Face::Nav {
            first,
            icon: page.icon(),
        };
        let label = page.label();
        Self {
            checked: selected,
            ..Self::new(face, label, label, Action::Go(page))
        }
    }

    pub fn segments(options: Vec<(String, bool, Action)>) -> Vec<Self> {
        let count = options.len();
        options
            .into_iter()
            .enumerate()
            .map(|(index, (label, selected, action))| Self {
                checked: selected,
                ..Self::new(
                    Face::Segment(Seam::of(index, count)),
                    &label,
                    &label,
                    action,
                )
            })
            .collect()
    }

    pub fn named(self, name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..self
        }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }
}
