mod attr;
mod field;

use std::collections::HashSet;
use std::ptr::NonNull;
use std::time::Duration;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFRetained;
use pith_core::Rect;
use pith_shell::{Accessibility, Focused, Geometry, InsertError, Inserted, Target};

use crate::consent;
use crate::events;

pub(crate) use field::AxField;

const MESSAGING_TIMEOUT: f32 = 0.25;
const CONFIRM_ATTEMPTS: usize = 10;
const CONFIRM_WAIT: Duration = Duration::from_millis(25);

pub(crate) struct Ax {
    system: CFRetained<AXUIElement>,
    geometry: Geometry,
    prepared: HashSet<(u32, Option<String>)>,
}

impl Ax {
    pub(crate) fn new(geometry: Geometry) -> Self {
        let system = unsafe { AXUIElement::new_system_wide() };
        unsafe { system.set_messaging_timeout(MESSAGING_TIMEOUT) };
        Self {
            system,
            geometry,
            prepared: HashSet::new(),
        }
    }

    fn focused_element(&self) -> Option<CFRetained<AXUIElement>> {
        attr::element(&self.system, attr::FOCUSED_ELEMENT).or_else(|| {
            let pid = NSWorkspace::sharedWorkspace()
                .frontmostApplication()?
                .processIdentifier();
            let application = unsafe { AXUIElement::new_application(pid) };
            attr::element(&application, attr::FOCUSED_ELEMENT)
        })
    }

    fn confirmed(&mut self, expected: i32) -> bool {
        for _ in 0..CONFIRM_ATTEMPTS {
            std::thread::sleep(CONFIRM_WAIT);
            if self
                .focused()
                .and_then(|field| field.position())
                .is_some_and(|(caret, _)| caret == expected)
            {
                return true;
            }
        }
        false
    }
}

fn bundle_id(pid: u32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid as libc::pid_t)?
        .bundleIdentifier()
        .map(|id| id.to_string())
}

impl Accessibility for Ax {
    type Focus = AxField;

    fn focused(&mut self) -> Option<AxField> {
        if !consent::trusted() {
            return None;
        }
        let element = self.focused_element()?;
        let mut pid: libc::pid_t = 0;
        if unsafe { element.pid(NonNull::from(&mut pid)) }
            != objc2_application_services::AXError::Success
        {
            return None;
        }
        let pid = u32::try_from(pid).ok()?;
        Some(AxField {
            element,
            pid,
            app: bundle_id(pid),
            space: self.geometry.get(),
        })
    }

    fn prepare(&mut self, field: &AxField) {
        if self.prepared.insert((field.pid, field.app.clone())) {
            let application = unsafe { AXUIElement::new_application(field.pid as libc::pid_t) };
            attr::set_true(&application, attr::MANUAL_ACCESSIBILITY);
        }
    }

    fn works(&mut self) -> Vec<Rect> {
        self.geometry.get().works()
    }

    fn insert(&mut self, text: &str, target: &Target) -> Result<Inserted, InsertError> {
        let field = self.focused().ok_or(InsertError::NoField)?;
        if field.id() != target.field_id {
            return Err(InsertError::NoField);
        }
        let (caret, _) = field.position().ok_or(InsertError::Unsupported)?;
        let expected =
            caret.saturating_add(i32::try_from(text.encode_utf16().count()).unwrap_or(0));
        let direct = attr::is_settable(&field.element, attr::SELECTED_TEXT)
            && attr::set_string(&field.element, attr::SELECTED_TEXT, text);
        if !direct {
            events::type_text(text).map_err(InsertError::Bus)?;
        }
        Ok(if self.confirmed(expected) {
            Inserted::Confirmed
        } else {
            Inserted::Unconfirmed
        })
    }
}
