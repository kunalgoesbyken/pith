use std::collections::BTreeSet;
use std::ffi::c_void;

use pith_core::{Rect, Rgb, SelectOutcome, TextStyle, normalize};
use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::Foundation::{E_FAIL, HWND, POINT};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::OBJID_CARET;
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId,
};
use windows::core::{BOOL, Interface, Result};

const POINTS_PER_INCH: f64 = 72.0;
const UNITS_PER_CHARACTER: i32 = 16;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x100_0000_01b3;

pub fn caret_range(element: &IUIAutomationElement) -> Result<IUIAutomationTextRange> {
    unsafe {
        if let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
        {
            let mut active = BOOL(0);
            if let Ok(range) = pattern.GetCaretRange(&mut active)
                && active.as_bool()
            {
                return Ok(range);
            }
        }
        let range = selection_range(element)?;
        range.MoveEndpointByRange(
            TextPatternRangeEndpoint_Start,
            &range,
            TextPatternRangeEndpoint_End,
        )?;
        Ok(range)
    }
}

fn selection_range(element: &IUIAutomationElement) -> Result<IUIAutomationTextRange> {
    unsafe {
        let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId)?;
        pattern.GetSelection()?.GetElement(0)
    }
}

pub fn has_selection(element: &IUIAutomationElement) -> bool {
    let Ok(range) = selection_range(element) else {
        return false;
    };
    unsafe {
        range
            .CompareEndpoints(
                TextPatternRangeEndpoint_Start,
                &range,
                TextPatternRangeEndpoint_End,
            )
            .map(|d| d != 0)
            .unwrap_or(false)
    }
}

fn expected_cap(text: &str) -> i32 {
    i32::try_from(text.encode_utf16().count() * 2 + 1).unwrap_or(i32::MAX)
}

fn selected_text(element: &IUIAutomationElement, expected: &str) -> Result<String> {
    let range = selection_range(element)?;
    unsafe {
        Ok(normalize(
            range.GetText(expected_cap(expected))?.display().to_string(),
        ))
    }
}

fn unit_counts(text: &str) -> BTreeSet<i32> {
    let crlf = text.replace('\n', "\r\n");
    [text, crlf.as_str()]
        .into_iter()
        .flat_map(|form| {
            [
                form.graphemes(true).count(),
                form.chars().count(),
                form.encode_utf16().count(),
            ]
        })
        .filter_map(|count| i32::try_from(count).ok())
        .collect()
}

fn range_covering(
    caret: &IUIAutomationTextRange,
    text: &str,
    units: i32,
) -> Option<IUIAutomationTextRange> {
    unsafe {
        let range = caret.Clone().ok()?;
        let moved = range
            .MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -units)
            .ok()?;
        (moved == -units
            && normalize(
                range
                    .GetText(expected_cap(text))
                    .ok()?
                    .display()
                    .to_string(),
            ) == text)
            .then_some(range)
    }
}

pub fn select_before_caret(element: &IUIAutomationElement, text: &str) -> SelectOutcome {
    unsafe {
        let Ok(caret) = caret_range(element) else {
            return SelectOutcome::Lost;
        };
        if has_selection(element) {
            return SelectOutcome::Lost;
        }
        let mut matched = false;
        for units in unit_counts(text) {
            let Some(range) = range_covering(&caret, text, units) else {
                continue;
            };
            matched = true;
            if range.Select().is_ok() && selected_text(element, text).is_ok_and(|now| now == text) {
                return SelectOutcome::Selected {
                    field_id: runtime_id(element),
                    text: text.to_string(),
                };
            }
            let _ = caret.Select();
        }
        if matched {
            SelectOutcome::Unsupported
        } else {
            SelectOutcome::Lost
        }
    }
}

pub fn collapse_selection(element: &IUIAutomationElement, text: &str) -> Result<()> {
    unsafe {
        if selected_text(element, text)? != text {
            return Err(E_FAIL.into());
        }
        caret_range(element)?.Select()
    }
}

pub fn document_range(element: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|pattern| pattern.DocumentRange())
            .ok()
    }
}

fn is_collapsed(range: &IUIAutomationTextRange) -> bool {
    unsafe {
        range
            .CompareEndpoints(
                TextPatternRangeEndpoint_Start,
                range,
                TextPatternRangeEndpoint_End,
            )
            .is_ok_and(|order| order == 0)
    }
}

fn neighbour(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
    endpoint: TextPatternRangeEndpoint,
    units: i32,
) -> Option<IUIAutomationTextRange> {
    unsafe {
        let range = caret.Clone().ok()?;
        let moved = range
            .MoveEndpointByUnit(endpoint, TextUnit_Character, units)
            .ok()?;
        if moved != units {
            return None;
        }
        if let Some(bounds) = bounds {
            keep_inside(&range, bounds);
            if is_collapsed(&range) {
                return None;
            }
        }
        Some(range)
    }
}

fn keep_inside(range: &IUIAutomationTextRange, bounds: &IUIAutomationTextRange) {
    unsafe {
        let start = TextPatternRangeEndpoint_Start;
        if range
            .CompareEndpoints(start, bounds, start)
            .is_ok_and(|order| order < 0)
        {
            let _ = range.MoveEndpointByRange(start, bounds, start);
        }
        let end = TextPatternRangeEndpoint_End;
        if range
            .CompareEndpoints(end, bounds, end)
            .is_ok_and(|order| order > 0)
        {
            let _ = range.MoveEndpointByRange(end, bounds, end);
        }
    }
}

pub fn text_around(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
    before: i32,
    after: i32,
) -> Result<(String, String)> {
    unsafe {
        let left = caret.Clone()?;
        left.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -before)?;
        let right = caret.Clone()?;
        right.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, after)?;
        if let Some(bounds) = bounds {
            keep_inside(&left, bounds);
            keep_inside(&right, bounds);
        }
        Ok((
            left.GetText(before.saturating_mul(UNITS_PER_CHARACTER))?
                .display()
                .to_string(),
            right
                .GetText(after.saturating_mul(UNITS_PER_CHARACTER))?
                .display()
                .to_string(),
        ))
    }
}

pub fn line_left(caret: &IUIAutomationTextRange) -> Option<i32> {
    let line = unsafe { caret.Clone() }.ok()?;
    unsafe { line.ExpandToEnclosingUnit(TextUnit_Line) }.ok()?;
    rects(&line)
        .into_iter()
        .find(|rect| rect.width > 0 && rect.height > 0)
        .map(|rect| rect.x)
}

fn rects(range: &IUIAutomationTextRange) -> Vec<Rect> {
    unsafe {
        let Ok(array) = range.GetBoundingRectangles() else {
            return Vec::new();
        };
        take_safe_array::<f64>(array)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| Rect {
                x: c[0].round() as i32,
                y: c[1].round() as i32,
                width: c[2].round() as i32,
                height: c[3].round() as i32,
            })
            .collect()
    }
}

fn uia_caret(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
    redacted: bool,
) -> Option<Rect> {
    if let Some(rect) = rects(caret)
        .into_iter()
        .find(|r| r.height > 0 && (0..=2).contains(&r.width))
    {
        return Some(rect);
    }
    unsafe {
        if !redacted
            && let Some(previous) = neighbour(caret, bounds, TextPatternRangeEndpoint_Start, -1)
        {
            let text = previous
                .GetText(UNITS_PER_CHARACTER)
                .map(|s| s.display().to_string())
                .unwrap_or_default();
            if !text.ends_with(['\r', '\n'])
                && let Some(last) = rects(&previous).into_iter().last()
            {
                return Some(Rect {
                    x: last.x + last.width,
                    y: last.y,
                    width: 1,
                    height: last.height,
                });
            }
        }
        if let Some(next) = neighbour(caret, bounds, TextPatternRangeEndpoint_End, 1)
            && let Some(first) = rects(&next).into_iter().next()
        {
            return Some(Rect {
                x: first.x,
                y: first.y,
                width: 1,
                height: first.height,
            });
        }
    }
    None
}

pub fn caret_probe(caret: &IUIAutomationTextRange) -> Option<Rect> {
    uia_caret(caret, None, true)
}

unsafe fn take_safe_array<T: Copy>(array: *mut SAFEARRAY) -> Vec<T> {
    if array.is_null() {
        return Vec::new();
    }
    unsafe {
        let lower = SafeArrayGetLBound(array, 1).unwrap_or(0);
        let upper = SafeArrayGetUBound(array, 1).unwrap_or(-1);
        let count = (upper - lower + 1).max(0) as usize;
        let mut data: *mut c_void = std::ptr::null_mut();
        let mut values = Vec::new();
        if SafeArrayAccessData(array, &mut data).is_ok() {
            values = std::slice::from_raw_parts(data as *const T, count).to_vec();
            let _ = SafeArrayUnaccessData(array);
        }
        let _ = SafeArrayDestroy(array);
        values
    }
}

pub fn gui_thread_info(window: Option<HWND>) -> Option<GUITHREADINFO> {
    let thread = window.map_or(0, |window| unsafe {
        GetWindowThreadProcessId(window, None)
    });
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    Some(info)
}

fn system_caret(foreground: HWND) -> Option<Rect> {
    let info = gui_thread_info(Some(foreground))?;
    unsafe {
        if info.hwndCaret.is_invalid() {
            return None;
        }
        let r = info.rcCaret;
        let mut points = [
            POINT {
                x: r.left,
                y: r.top,
            },
            POINT {
                x: r.right,
                y: r.bottom,
            },
        ];
        MapWindowPoints(Some(info.hwndCaret), None, &mut points);
        let height = points[1].y - points[0].y;
        (height > 0).then(|| Rect {
            x: points[0].x,
            y: points[0].y,
            width: (points[1].x - points[0].x).max(1),
            height,
        })
    }
}

fn accessible_caret(foreground: HWND) -> Option<Rect> {
    let info = gui_thread_info(Some(foreground))?;
    unsafe {
        let window = if info.hwndFocus.is_invalid() {
            foreground
        } else {
            info.hwndFocus
        };
        let mut raw: *mut c_void = std::ptr::null_mut();
        AccessibleObjectFromWindow(window, OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw)
            .ok()?;
        if raw.is_null() {
            return None;
        }
        let accessible = IAccessible::from_raw(raw);
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        accessible
            .accLocation(
                &mut x,
                &mut y,
                &mut width,
                &mut height,
                &VARIANT::from(0i32),
            )
            .ok()?;
        (height > 0).then_some(Rect {
            x,
            y,
            width: width.max(1),
            height,
        })
    }
}

pub fn caret_rect(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
    foreground: Option<HWND>,
    trailing_edge: Option<bool>,
    redacted: bool,
) -> Option<Rect> {
    if let Some(rtl) = trailing_edge {
        let last = neighbour(caret, bounds, TextPatternRangeEndpoint_Start, -1)?;
        return rects(&last)
            .into_iter()
            .rev()
            .find(|r| r.height > 0 && r.width > 0)
            .map(|rect| Rect {
                x: if rtl { rect.x } else { rect.x + rect.width },
                width: 1,
                ..rect
            });
    }
    let uia = uia_caret(caret, bounds, redacted);
    let system = foreground.and_then(system_caret);
    match (uia, system) {
        (Some(u), Some(s)) if (u.x - s.x).abs() <= 6 && s.height < u.height => Some(s),
        (Some(u), _) => Some(u),
        (None, Some(s)) => Some(s),
        (None, None) => foreground.and_then(accessible_caret),
    }
}

pub fn font(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
    dpi: u32,
) -> TextStyle {
    unsafe {
        let Some(range) = neighbour(caret, bounds, TextPatternRangeEndpoint_Start, -1)
            .or_else(|| neighbour(caret, bounds, TextPatternRangeEndpoint_End, 1))
            .or_else(|| caret.Clone().ok())
        else {
            return TextStyle::default();
        };
        let family = range
            .GetAttributeValue(UIA_FontNameAttributeId)
            .ok()
            .map(|v| v.to_string())
            .filter(|s| !s.is_empty());
        let px = range
            .GetAttributeValue(UIA_FontSizeAttributeId)
            .ok()
            .and_then(|v| f64::try_from(&v).ok())
            .filter(|points| *points > 0.0)
            .map(|points| (points * f64::from(dpi) / POINTS_PER_INCH) as f32);
        let color = foreground(&range);
        TextStyle { family, px, color }
    }
}

fn foreground(range: &IUIAutomationTextRange) -> Option<Rgb> {
    unsafe {
        range
            .GetAttributeValue(UIA_ForegroundColorAttributeId)
            .ok()
            .and_then(|v| i32::try_from(&v).ok())
            .map(|color| Rgb::from_bgr(color as u32))
    }
}

pub fn after_color(
    caret: &IUIAutomationTextRange,
    bounds: Option<&IUIAutomationTextRange>,
) -> Option<Rgb> {
    neighbour(caret, bounds, TextPatternRangeEndpoint_End, 1).and_then(|range| foreground(&range))
}

pub fn composing(element: &IUIAutomationElement) -> bool {
    unsafe {
        let Ok(pattern) =
            element.GetCurrentPatternAs::<IUIAutomationTextEditPattern>(UIA_TextEditPatternId)
        else {
            return false;
        };
        let Ok(range) = pattern.GetActiveComposition() else {
            return false;
        };
        range.GetText(1).map(|t| !t.is_empty()).unwrap_or(false)
    }
}

pub fn runtime_id(element: &IUIAutomationElement) -> u64 {
    unsafe {
        let Ok(array) = element.GetRuntimeId() else {
            return 0;
        };
        take_safe_array::<i32>(array)
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .fold(FNV_OFFSET, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
            })
    }
}
