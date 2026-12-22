use pith_core::KeyAction;

use super::step::{Event, Step};
use crate::ui::{KeyHint, Scale, Slot, Surface, Theme};

#[derive(Debug)]
pub struct Model {
    pub theme: Theme,
    pub scale: Scale,
    pub step: Step,
    pub promise: String,
    pub hints: Vec<KeyHint>,
    pub tried: Vec<KeyAction>,
    pub tab: bool,
    pub start_offered: bool,
    pub scroll: i32,
    pub limit: i32,
    pub room: i32,
}

thread_local! {
    static STATE: Slot<Model> = const { Slot::new() };
}

pub fn install(model: Model) {
    STATE.with(|slot| slot.install(model));
}

pub fn clear() {
    STATE.with(Slot::clear);
}

pub fn read<R>(view: impl FnOnce(&Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.read(view))
}

pub fn update<R>(change: impl FnOnce(&mut Model) -> R) -> Option<R> {
    STATE.with(|slot| slot.update(change))
}

impl Model {
    pub fn advance(&mut self, event: Event) -> bool {
        let was_practice = self.step.practice_enabled();
        self.step = std::mem::replace(&mut self.step, Step::Preparing).next(event);
        self.step.practice_enabled() && !was_practice
    }

    pub fn mark_tried(&mut self, action: KeyAction) -> bool {
        let wanted = self.step.practice_enabled()
            && self.hints.iter().any(|hint| hint.action == action)
            && !self.tried.contains(&action);
        if wanted {
            self.tried.push(action);
        }
        wanted
    }

    pub fn surface(&self) -> Surface {
        Surface {
            theme: self.theme,
            scale: self.scale,
            backdrop: self.theme.palette.page,
        }
    }

    pub fn scroll_by(&mut self, by: i32) -> bool {
        let next = self.scroll.saturating_add(by).clamp(0, self.room);
        let moved = next != self.scroll;
        self.scroll = next;
        moved
    }

    pub fn fit(&mut self, natural: i32, frame_extra: i32) -> i32 {
        let shown = natural.min(self.limit.saturating_sub(frame_extra).max(0));
        self.room = (natural - shown).max(0);
        self.scroll_by(0);
        shown
    }
}
