use std::ptr::NonNull;
use std::time::Duration;

use objc2_core_foundation::{CFRetained, CFString, CFType};

use crate::keyboard::TISGetInputSourceProperty;
use crate::main_thread::call;

const WAIT: Duration = Duration::from_millis(250);
const ROMAN_MODE: &str = "com.apple.inputmethod.Roman";

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardInputSource() -> *mut CFType;
    static kTISPropertyInputSourceType: &'static CFString;
    static kTISPropertyInputModeID: &'static CFString;
    static kTISTypeKeyboardInputMode: &'static CFString;
    static kTISTypeKeyboardInputMethodWithoutModes: &'static CFString;
}

fn property(source: &CFRetained<CFType>, key: &CFString) -> Option<String> {
    let value = unsafe { TISGetInputSourceProperty(CFRetained::as_ptr(source).as_ptr(), key) };
    unsafe { value.cast::<CFString>().as_ref() }.map(ToString::to_string)
}

fn builds_words() -> bool {
    let Some(source) = NonNull::new(unsafe { TISCopyCurrentKeyboardInputSource() }) else {
        return false;
    };
    let source = unsafe { CFRetained::from_raw(source) };
    let Some(kind) = property(&source, unsafe { kTISPropertyInputSourceType }) else {
        return false;
    };
    if kind == unsafe { kTISTypeKeyboardInputMethodWithoutModes }.to_string() {
        return true;
    }
    kind == unsafe { kTISTypeKeyboardInputMode }.to_string()
        && property(&source, unsafe { kTISPropertyInputModeID }).as_deref() != Some(ROMAN_MODE)
}

pub(crate) fn composes() -> bool {
    call(WAIT, builds_words).unwrap_or(false)
}
