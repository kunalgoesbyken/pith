use windows::Win32::Foundation::{HWND, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::WindowsAndMessaging::{WA_INACTIVE, WINDOW_EX_STYLE, WINDOW_STYLE};
use windows::core::Result;

use super::metrics::{height, width};
use super::theme::{Theme, colorref};

fn set_attribute<T>(
    hwnd: HWND,
    attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    value: &T,
) -> Result<()> {
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute,
            (value as *const T).cast(),
            size_of::<T>() as u32,
        )
    }
}

fn caption_text(theme: &Theme, active: bool) -> u32 {
    match (theme.is_contrast(), active) {
        (true, _) => DWMWA_COLOR_DEFAULT,
        (false, true) => colorref(theme.palette.text).0,
        (false, false) => colorref(theme.palette.text_tertiary).0,
    }
}

pub fn set_caption_active(hwnd: HWND, theme: &Theme, active: bool) {
    let _ = set_attribute(hwnd, DWMWA_TEXT_COLOR, &caption_text(theme, active));
}

pub fn set_caption_for(hwnd: HWND, theme: &Theme, activation: WPARAM) {
    let active = activation.0 & 0xFFFF != WA_INACTIVE as usize;
    set_caption_active(hwnd, theme, active);
}

pub fn apply(hwnd: HWND, theme: &Theme) {
    let dark = i32::from(theme.is_dark());
    let _ = set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark);
    let _ = set_attribute::<DWM_WINDOW_CORNER_PREFERENCE>(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &DWMWCP_ROUND,
    );
    let caption = if theme.is_contrast() {
        DWMWA_COLOR_DEFAULT
    } else {
        colorref(theme.palette.base).0
    };
    let _ = set_attribute(hwnd, DWMWA_CAPTION_COLOR, &caption);
    set_caption_active(hwnd, theme, true);
}

pub fn frame_size(client: RECT, style: WINDOW_STYLE, dpi: u32) -> (i32, i32) {
    let mut frame = client;
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi);
    }
    (width(frame), height(frame))
}
