use std::sync::Arc;

use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFHash, CFRetained, CFType, CGRect};
use pith_core::{Rect, TextStyle};
use pith_shell::{Area, Focused, Role, Space};

use super::attr;
use crate::input_source;

pub(crate) struct AxField {
    pub(crate) element: CFRetained<AXUIElement>,
    pub(crate) pid: u32,
    pub(crate) app: Option<String>,
    pub(crate) space: Arc<Space>,
}

fn id_of(element: &AXUIElement) -> u64 {
    CFHash(Some(AsRef::<CFType>::as_ref(element))) as u64
}

impl AxField {
    fn pixels(&self, rect: &CGRect) -> Option<Rect> {
        (!attr::empty_rect(rect)).then(|| {
            self.space.pixels(Area {
                x: rect.origin.x,
                y: rect.origin.y,
                width: rect.size.width,
                height: rect.size.height,
            })
        })
    }

    fn character_count(&self) -> Option<i64> {
        attr::number(&self.element, attr::CHARACTER_COUNT)
    }

    fn selection(&self) -> Option<(i64, i64)> {
        attr::range(&self.element, attr::SELECTED_RANGE)
    }
}

impl Focused for AxField {
    fn id(&self) -> u64 {
        id_of(&self.element)
    }

    fn app(&self) -> Option<String> {
        self.app.clone()
    }

    fn pid(&self) -> u32 {
        self.pid
    }

    fn role(&self) -> Role {
        if attr::string(&self.element, attr::SUBROLE).as_deref() == Some(attr::SECURE_SUBROLE) {
            return Role::Password;
        }
        match attr::string(&self.element, attr::ROLE) {
            Some(role) if attr::TEXT_ROLES.contains(&role.as_str()) => Role::Text,
            _ => Role::Other,
        }
    }

    fn position(&self) -> Option<(i32, i32)> {
        let (location, _) = self.selection()?;
        let count = self.character_count().or_else(|| {
            attr::string(&self.element, attr::VALUE)
                .map(|value| value.encode_utf16().count() as i64)
        })?;
        Some((i32::try_from(location).ok()?, i32::try_from(count).ok()?))
    }

    fn position_without_text(&self) -> Option<(i32, i32)> {
        let (location, _) = self.selection()?;
        let count = self.character_count().unwrap_or(location);
        Some((i32::try_from(location).ok()?, i32::try_from(count).ok()?))
    }

    fn text(&self, start: i32, end: i32) -> Option<String> {
        if end <= start {
            return Some(String::new());
        }
        attr::text_in(&self.element, i64::from(start), i64::from(end - start))
    }

    fn glyph(&self, offset: i32) -> Option<Rect> {
        let bounds = attr::bounds_of(&self.element, i64::from(offset), 1)?;
        self.pixels(&bounds)
    }

    fn element(&self) -> Option<Rect> {
        self.pixels(&attr::rect(&self.element, attr::FRAME)?)
    }

    fn has_selection(&self) -> bool {
        self.selection().is_some_and(|(_, length)| length > 0)
    }

    fn composing(&self) -> bool {
        match attr::marked(&self.element) {
            attr::Marked::Text => true,
            attr::Marked::Nothing => false,
            attr::Marked::Unknown => input_source::composes(),
        }
    }

    fn style(&self, _caret: i32) -> TextStyle {
        TextStyle::default()
    }

    fn window_title(&self) -> String {
        attr::element(&self.element, attr::WINDOW)
            .and_then(|window| attr::string(&window, attr::TITLE))
            .unwrap_or_default()
    }
}
