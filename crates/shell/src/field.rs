use std::fmt;
use std::time::Duration;

use pith_core::{Config, FieldSnapshot, Rect};

#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Field(Box<FieldSnapshot>, Option<Rect>),
    Nothing,
}

pub enum Report {
    Reading(Reading, Option<u64>),
    Inserted(Result<Inserted, InsertError>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub field_id: u64,
    pub app: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserted {
    Confirmed,
    Unconfirmed,
}

#[derive(Debug)]
pub enum InsertError {
    NoField,
    Unsupported,
    Rejected,
    TimedOut,
    Bus(String),
}

impl fmt::Display for InsertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoField => f.write_str("no field has the focus"),
            Self::Unsupported => f.write_str("the field does not accept inserted text"),
            Self::Rejected => f.write_str("the field refused the inserted text"),
            Self::TimedOut => f.write_str("the field did not answer in time"),
            Self::Bus(error) => write!(f, "accessibility bus: {error}"),
        }
    }
}

impl std::error::Error for InsertError {}

pub trait Fields {
    fn request(&self, id: u64);
    fn refresh(&self);
    fn insert(&self, text: String, target: Target);
    fn set_config(&self, config: &Config);
    fn read_ms(&self) -> u64 {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasteTarget(pub u64);

pub const PASTE_FOCUS_SETTLE: Duration = Duration::from_millis(150);
pub const PASTE_FOCUS_MOVED: &str = "the focus moved before the paste, nothing was pasted";

pub trait Paster {
    fn focus(&self) -> Option<PasteTarget>;
    fn paste(&self, text: String, focus: PasteTarget, target: Target);
    fn finish(self: Box<Self>);
}
