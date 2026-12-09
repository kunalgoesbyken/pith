use atspi::CoordType;
use pith_core::Rect;
use pith_shell::on_screen;

#[derive(Clone, Copy)]
pub(crate) enum Space {
    Screen,
    Window(Option<Rect>),
}

impl Space {
    pub(crate) fn coords(self) -> CoordType {
        match self {
            Self::Screen => CoordType::Screen,
            Self::Window(_) => CoordType::Window,
        }
    }

    pub(crate) fn locate(self, local: Rect) -> Option<Rect> {
        match self {
            Self::Screen => Some(local),
            Self::Window(frame) => on_screen(local, frame?),
        }
    }
}
