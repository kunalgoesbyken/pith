use windows::Win32::Foundation::POINT;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SPI_SETCLIENTAREAANIMATION, SPI_SETICONMETRICS,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
};
use windows::core::BOOL;

use crate::ui::{BASE_DPI, Taskbar, Theme, is_theme_change};

const DEFAULT_ICON_PX: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub theme: Theme,
    pub taskbar: Taskbar,
    pub animated: bool,
    pub icon_px: u32,
}

impl Appearance {
    pub fn detect() -> Self {
        let theme = Theme::detect();
        Self {
            theme,
            taskbar: Taskbar::of(&theme),
            animated: animations_enabled(),
            icon_px: icon_px(),
        }
    }
}

pub fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    enabled.as_bool()
}

fn primary_dpi() -> u32 {
    let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let (mut dpi_x, mut dpi_y) = (BASE_DPI, BASE_DPI);
    let _ = unsafe { GetDpiForMonitor(primary, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    dpi_x
}

fn icon_px() -> u32 {
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, primary_dpi()) };
    u32::try_from(size)
        .ok()
        .filter(|size| *size > 0)
        .unwrap_or(DEFAULT_ICON_PX)
}

pub fn is_animation_change(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    message == WM_SETTINGCHANGE
        && lparam.0 == 0
        && wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize
}

pub fn is_appearance_change(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    match message {
        WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE | WM_DPICHANGED => true,
        WM_SETTINGCHANGE => {
            is_theme_change(message, wparam, lparam)
                || is_animation_change(message, wparam, lparam)
                || (lparam.0 == 0 && wparam.0 == SPI_SETICONMETRICS.0 as usize)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_client_area_animation_setting_counts_as_an_animation_change() {
        let animation = WPARAM(SPI_SETCLIENTAREAANIMATION.0 as usize);
        let icons = WPARAM(SPI_SETICONMETRICS.0 as usize);
        assert!(is_animation_change(WM_SETTINGCHANGE, animation, LPARAM(0)));
        assert!(!is_animation_change(WM_SETTINGCHANGE, icons, LPARAM(0)));
        assert!(!is_animation_change(WM_SETTINGCHANGE, animation, LPARAM(1)));
        assert!(!is_animation_change(WM_THEMECHANGED, animation, LPARAM(0)));
        assert!(is_appearance_change(WM_SETTINGCHANGE, animation, LPARAM(0)));
        assert!(is_appearance_change(WM_SETTINGCHANGE, icons, LPARAM(0)));
    }
}
