use pith_core::{Look, PAUSED_GREY};

use super::theme::{Mode, Taskbar, Theme};

pub const APP: Look = Look::ON_LIGHT;
pub const EXE: Look = Look::ON_DARK;

pub fn app(theme: &Theme) -> Look {
    match theme.mode {
        Mode::Light => Look::ON_LIGHT,
        Mode::Dark => Look::ON_DARK,
        Mode::Contrast => Look::single(theme.palette.text),
    }
}

pub fn tray(taskbar: Taskbar, active: bool) -> Look {
    match (taskbar, active) {
        (Taskbar::Contrast { dim, .. }, false) => Look::single(dim),
        (_, false) => Look::single(PAUSED_GREY),
        (Taskbar::Dark, true) => Look::ON_DARK,
        (Taskbar::Light, true) => Look::ON_LIGHT,
        (Taskbar::Contrast { text, .. }, true) => Look::single(text),
    }
}
