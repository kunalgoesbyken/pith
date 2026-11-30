use super::lines::Tidied;
use super::signoff::{SignOff, sign_off_for};
use crate::Recalled;
use crate::recent::Window;

pub const SOURCE: &str = "About you";

#[derive(Debug)]
pub struct Profile {
    lines: Vec<String>,
    window: Window,
}

impl Default for Profile {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl PartialEq for Profile {
    fn eq(&self, other: &Self) -> bool {
        self.lines == other.lines
    }
}

impl Eq for Profile {}

impl Profile {
    pub fn new(lines: Vec<String>) -> Self {
        Self {
            window: Window::standing(SOURCE, &lines),
            lines,
        }
    }

    pub fn typed(text: &str) -> (Self, Tidied) {
        let tidied = Tidied::typed(text);
        (Self::new(tidied.lines.clone()), tidied)
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub(crate) fn window(&self) -> &Window {
        &self.window
    }

    pub fn everything(&self) -> Recalled {
        Recalled::standing(self)
    }

    pub fn has_sign_off(&self, sign_off: &SignOff) -> bool {
        self.lines
            .iter()
            .filter_map(|line| SignOff::from_line(line))
            .any(|known| known.same_as(sign_off))
    }

    pub fn sign_off_for(&self, before: &str) -> Option<SignOff> {
        sign_off_for(&self.lines, before)
    }
}
