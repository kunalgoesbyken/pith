use std::ffi::c_void;
use std::ptr::{NonNull, null};

use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFNumber, CFRange, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};

pub(crate) const FOCUSED_ELEMENT: &str = "AXFocusedUIElement";
pub(crate) const ROLE: &str = "AXRole";
pub(crate) const SUBROLE: &str = "AXSubrole";
pub(crate) const VALUE: &str = "AXValue";
pub(crate) const SELECTED_RANGE: &str = "AXSelectedTextRange";
pub(crate) const SELECTED_TEXT: &str = "AXSelectedText";
pub(crate) const CHARACTER_COUNT: &str = "AXNumberOfCharacters";
pub(crate) const FRAME: &str = "AXFrame";
pub(crate) const WINDOW: &str = "AXWindow";
pub(crate) const TITLE: &str = "AXTitle";
pub(crate) const STRING_FOR_RANGE: &str = "AXStringForRange";
pub(crate) const BOUNDS_FOR_RANGE: &str = "AXBoundsForRange";
pub(crate) const MARKED_RANGE: &str = "AXTextInputMarkedRange";
pub(crate) const MANUAL_ACCESSIBILITY: &str = "AXManualAccessibility";
pub(crate) const SECURE_SUBROLE: &str = "AXSecureTextField";
pub(crate) const TEXT_ROLES: [&str; 3] = ["AXTextField", "AXTextArea", "AXComboBox"];

const EMPTY_RECT: CGRect = CGRect {
    origin: CGPoint { x: 0.0, y: 0.0 },
    size: CGSize {
        width: 0.0,
        height: 0.0,
    },
};

pub(crate) fn copy(element: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let key = CFString::from_str(name);
    let mut out: *const CFType = null();
    let error = unsafe { element.copy_attribute_value(&key, NonNull::from(&mut out)) };
    if error != AXError::Success {
        return None;
    }
    NonNull::new(out.cast_mut()).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

pub(crate) enum Marked {
    Text,
    Nothing,
    Unknown,
}

pub(crate) fn marked(element: &AXUIElement) -> Marked {
    let key = CFString::from_str(MARKED_RANGE);
    let mut out: *const CFType = null();
    let error = unsafe { element.copy_attribute_value(&key, NonNull::from(&mut out)) };
    if error == AXError::NoValue {
        return Marked::Nothing;
    }
    if error != AXError::Success {
        return Marked::Unknown;
    }
    let length = NonNull::new(out.cast_mut())
        .map(|raw| unsafe { CFRetained::from_raw(raw) })
        .and_then(|value| {
            let empty = CFRange {
                location: 0,
                length: 0,
            };
            unwrap(&value, AXValueType::CFRange, empty)
        })
        .map_or(0, |range| range.length);
    if length > 0 {
        Marked::Text
    } else {
        Marked::Nothing
    }
}

fn copy_parameterized(
    element: &AXUIElement,
    name: &str,
    parameter: &CFType,
) -> Option<CFRetained<CFType>> {
    let key = CFString::from_str(name);
    let mut out: *const CFType = null();
    let error = unsafe {
        element.copy_parameterized_attribute_value(&key, parameter, NonNull::from(&mut out))
    };
    if error != AXError::Success {
        return None;
    }
    NonNull::new(out.cast_mut()).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

pub(crate) fn string(element: &AXUIElement, name: &str) -> Option<String> {
    copy(element, name)?
        .downcast_ref::<CFString>()
        .map(ToString::to_string)
}

pub(crate) fn number(element: &AXUIElement, name: &str) -> Option<i64> {
    copy(element, name)?.downcast_ref::<CFNumber>()?.as_i64()
}

pub(crate) fn element(parent: &AXUIElement, name: &str) -> Option<CFRetained<AXUIElement>> {
    copy(parent, name)?.downcast::<AXUIElement>().ok()
}

fn unwrap<T>(value: &CFType, kind: AXValueType, mut out: T) -> Option<T> {
    let value = value.downcast_ref::<AXValue>()?;
    unsafe { value.value(kind, NonNull::from(&mut out).cast::<c_void>()) }.then_some(out)
}

fn wrap<T>(kind: AXValueType, value: &T) -> Option<CFRetained<AXValue>> {
    unsafe { AXValue::new(kind, NonNull::from(value).cast::<c_void>()) }
}

pub(crate) fn range(element: &AXUIElement, name: &str) -> Option<(i64, i64)> {
    let empty = CFRange {
        location: 0,
        length: 0,
    };
    let range = unwrap(&*copy(element, name)?, AXValueType::CFRange, empty)?;
    Some((range.location as i64, range.length as i64))
}

pub(crate) fn rect(element: &AXUIElement, name: &str) -> Option<CGRect> {
    unwrap(&*copy(element, name)?, AXValueType::CGRect, EMPTY_RECT)
}

pub(crate) fn text_in(element: &AXUIElement, start: i64, length: i64) -> Option<String> {
    let range = CFRange {
        location: start as isize,
        length: length as isize,
    };
    let parameter = wrap(AXValueType::CFRange, &range)?;
    copy_parameterized(element, STRING_FOR_RANGE, &parameter)?
        .downcast_ref::<CFString>()
        .map(ToString::to_string)
}

pub(crate) fn bounds_of(element: &AXUIElement, start: i64, length: i64) -> Option<CGRect> {
    let range = CFRange {
        location: start as isize,
        length: length as isize,
    };
    let parameter = wrap(AXValueType::CFRange, &range)?;
    unwrap(
        &*copy_parameterized(element, BOUNDS_FOR_RANGE, &parameter)?,
        AXValueType::CGRect,
        EMPTY_RECT,
    )
}

pub(crate) fn set_string(element: &AXUIElement, name: &str, text: &str) -> bool {
    let key = CFString::from_str(name);
    let value = CFString::from_str(text);
    unsafe { element.set_attribute_value(&key, &value) == AXError::Success }
}

pub(crate) fn set_true(element: &AXUIElement, name: &str) -> bool {
    let key = CFString::from_str(name);
    let yes = objc2_core_foundation::CFBoolean::new(true);
    unsafe { element.set_attribute_value(&key, yes) == AXError::Success }
}

pub(crate) fn is_settable(element: &AXUIElement, name: &str) -> bool {
    let key = CFString::from_str(name);
    let mut settable = 0u8;
    let error = unsafe { element.is_attribute_settable(&key, NonNull::from(&mut settable)) };
    error == AXError::Success && settable != 0
}

pub(crate) fn empty_rect(rect: &CGRect) -> bool {
    rect.size.width <= 0.0 || rect.size.height <= 0.0
}
