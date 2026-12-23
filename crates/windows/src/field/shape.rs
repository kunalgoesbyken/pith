use pith_core::Rect;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationElement, IUIAutomationTextRange, UIA_AriaPropertiesPropertyId,
    UIA_DataItemControlTypeId, UIA_EditControlTypeId, UIA_IsGridItemPatternAvailablePropertyId,
    UIA_IsTableItemPatternAvailablePropertyId, UIA_ListItemControlTypeId,
    UIA_TreeItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW};
use windows::core::BSTR;

use crate::field::caret::line_left;
use crate::field::foreground::class_name;

const DIALOG_CLASS: &str = "#32770";
const EDIT_CLASS: &str = "edit";
const RICH_EDIT_PREFIX: &str = "richedit";
const ES_MULTILINE: u32 = 0x0004;
const ARIA_MULTILINE: &str = "multiline";
const ARIA_TRUE: &str = "true";
const ITEM_REACH: usize = 4;
const MAX_INSET_PARTS: i32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub tab_moves_on: bool,
    pub inset: i32,
}

pub fn of(
    automation: &IUIAutomation,
    element: &IUIAutomationElement,
    caret: &IUIAutomationTextRange,
    root: HWND,
    frame: Option<Rect>,
) -> Shape {
    Shape {
        tab_moves_on: tab_moves_on(automation, element, caret, root),
        inset: text_inset(caret, frame),
    }
}

pub fn text_box(frame: Option<Rect>, inset: i32) -> Option<Rect> {
    frame
        .filter(|frame| frame.width > 0 && frame.height > 0)
        .map(|frame| {
            let inset = inset.clamp(0, frame.width / MAX_INSET_PARTS);
            Rect {
                x: frame.x + inset,
                width: frame.width - 2 * inset,
                ..frame
            }
        })
}

fn text_inset(caret: &IUIAutomationTextRange, frame: Option<Rect>) -> i32 {
    let (Some(frame), Some(left)) = (frame, line_left(caret)) else {
        return 0;
    };
    let gap = left - frame.x;
    if (0..=frame.width / MAX_INSET_PARTS).contains(&gap) {
        gap
    } else {
        0
    }
}

fn tab_moves_on(
    automation: &IUIAutomation,
    element: &IUIAutomationElement,
    caret: &IUIAutomationTextRange,
    root: HWND,
) -> bool {
    if class_name(root) == DIALOG_CLASS {
        return true;
    }
    match multiline(element) {
        Some(multiline) => !multiline,
        None => in_cell_or_row(automation, element, caret),
    }
}

fn multiline(element: &IUIAutomationElement) -> Option<bool> {
    native_multiline(element).or_else(|| aria_multiline(element))
}

fn native_multiline(element: &IUIAutomationElement) -> Option<bool> {
    let window = unsafe { element.CurrentNativeWindowHandle() }
        .ok()
        .filter(|window| !window.0.is_null())?;
    let class = class_name(window).to_ascii_lowercase();
    if class != EDIT_CLASS && !class.starts_with(RICH_EDIT_PREFIX) {
        return None;
    }
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    Some(style & ES_MULTILINE != 0)
}

fn aria_multiline(element: &IUIAutomationElement) -> Option<bool> {
    if unsafe { element.CurrentControlType() }.ok()? != UIA_EditControlTypeId {
        return None;
    }
    let value: VARIANT =
        unsafe { element.GetCurrentPropertyValue(UIA_AriaPropertiesPropertyId) }.ok()?;
    let properties = BSTR::try_from(&value).ok()?.display().to_string();
    properties
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| key.trim() == ARIA_MULTILINE)
        .map(|(_, value)| value.trim() == ARIA_TRUE)
}

fn in_cell_or_row(
    automation: &IUIAutomation,
    element: &IUIAutomationElement,
    caret: &IUIAutomationTextRange,
) -> bool {
    let Ok(walker) = (unsafe { automation.ControlViewWalker() }) else {
        return false;
    };
    let mut current = unsafe { caret.GetEnclosingElement() }
        .ok()
        .or_else(|| Some(element.clone()));
    for _ in 0..ITEM_REACH {
        let Some(item) = current else {
            return false;
        };
        if is_item(&item) {
            return true;
        }
        current = unsafe { walker.GetParentElement(&item) }.ok();
    }
    false
}

fn is_item(element: &IUIAutomationElement) -> bool {
    let control = unsafe { element.CurrentControlType() };
    let listed = control.is_ok_and(|control| {
        [
            UIA_DataItemControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_TreeItemControlTypeId,
        ]
        .contains(&control)
    });
    listed
        || [
            UIA_IsTableItemPatternAvailablePropertyId,
            UIA_IsGridItemPatternAvailablePropertyId,
        ]
        .into_iter()
        .any(|property| available(element, property))
}

fn available(
    element: &IUIAutomationElement,
    property: windows::Win32::UI::Accessibility::UIA_PROPERTY_ID,
) -> bool {
    unsafe { element.GetCurrentPropertyValue(property) }
        .ok()
        .and_then(|value| bool::try_from(&value).ok())
        .unwrap_or(false)
}
