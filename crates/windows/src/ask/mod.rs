mod layout;
mod window;

use std::cell::RefCell;

use crate::ui::{Scale, Slot, Theme};

pub use window::AskWindow;

pub use pith_core::MAX_ASK_HITS as MAX_ROWS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub excerpt: String,
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskEvent {
    Submit(String),
    Open(usize),
    Copy,
    Closed,
}

pub(crate) struct Model {
    pub theme: Theme,
    pub scale: Scale,
    pub status: String,
    pub rows: Vec<Row>,
    pub excerpts: Vec<String>,
}

thread_local! {
    static STATE: Slot<Model> = const { Slot::new() };
    static EVENTS: RefCell<Vec<AskEvent>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn install(model: Model) {
    STATE.with(|slot| slot.install(model));
}

pub(crate) fn clear() {
    STATE.with(Slot::clear);
}

pub(crate) fn read<R>(view: impl FnOnce(&Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.read(view))
}

pub(crate) fn update<R>(change: impl FnOnce(&mut Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.update(change))
}

pub(crate) fn emit(event: AskEvent) {
    EVENTS.with(|events| events.borrow_mut().push(event));
}

pub fn take_events() -> Vec<AskEvent> {
    EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}
