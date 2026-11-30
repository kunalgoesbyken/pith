use std::cell::Cell;

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

pub use pith_core::Rgb;
use pith_core::{Scheme, blend};

use crate::system::registry::{apps_use_dark_theme, system_uses_dark_theme};

const INK_HOVER_ALPHA: u32 = 235;
const INK_PRESSED_ALPHA: u32 = 204;

pub fn d2d(color: Rgb) -> D2D1_COLOR_F {
    let [r, g, b] = color.unit_channels();
    D2D1_COLOR_F { r, g, b, a: 1.0 }
}

pub fn colorref(color: Rgb) -> COLORREF {
    COLORREF(color.bgr())
}

fn system_color(index: SYS_COLOR_INDEX) -> Rgb {
    Rgb::from_bgr(unsafe { GetSysColor(index) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub base: Rgb,
    pub hover: Rgb,
    pub pressed: Rgb,
    pub on: Rgb,
}

impl Accent {
    fn ink(text: Rgb, page: Rgb) -> Self {
        Self {
            base: text,
            hover: blend(text, page, INK_HOVER_ALPHA),
            pressed: blend(text, page, INK_PRESSED_ALPHA),
            on: page,
        }
    }

    fn highlight() -> Self {
        let base = system_color(COLOR_HIGHLIGHT);
        Self {
            base,
            hover: base,
            pressed: base,
            on: system_color(COLOR_HIGHLIGHTTEXT),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub base: Rgb,
    pub page: Rgb,
    pub field: Rgb,
    pub raised: Rgb,
    pub text: Rgb,
    pub text_secondary: Rgb,
    pub text_tertiary: Rgb,
    pub divider: Rgb,
    pub stroke: Rgb,
    pub stroke_strong: Rgb,
    pub wash: Rgb,
    pub selected: Rgb,
    pub track: Rgb,
    pub bar: Rgb,
    pub accent: Accent,
    pub danger: Rgb,
}

impl Palette {
    fn light() -> Self {
        let scheme = Scheme::LIGHT;
        Self {
            base: Rgb(0xF1ECE2),
            page: scheme.page,
            field: Rgb::WHITE,
            raised: Rgb::WHITE,
            text: scheme.text,
            text_secondary: scheme.text_secondary,
            text_tertiary: Rgb(0x6A6256),
            divider: Rgb(0xE7E1D4),
            stroke: Rgb(0xBDB4A3),
            stroke_strong: Rgb(0x8A8172),
            wash: Rgb(0xF0EDE7),
            selected: Rgb(0xE0DBD2),
            track: Rgb(0xEEEBE5),
            bar: Rgb(0xAFABA6),
            accent: Accent::ink(scheme.text, scheme.page),
            danger: Rgb(0xB42318),
        }
    }

    fn dark() -> Self {
        let scheme = Scheme::DARK;
        Self {
            base: Rgb(0x1B1916),
            page: scheme.page,
            field: Rgb(0x2C2925),
            raised: Rgb(0x3A3631),
            text: scheme.text,
            text_secondary: scheme.text_secondary,
            text_tertiary: Rgb(0x8F887B),
            divider: Rgb(0x353129),
            stroke: Rgb(0x4D473E),
            stroke_strong: Rgb(0x8C8577),
            wash: Rgb(0x2F2C28),
            selected: Rgb(0x2C2A26),
            track: Rgb(0x312E2A),
            bar: Rgb(0x6C6862),
            accent: Accent::ink(scheme.text, scheme.page),
            danger: Rgb(0xF4877B),
        }
    }

    fn contrast() -> Self {
        let window = system_color(COLOR_WINDOW);
        let text = system_color(COLOR_WINDOWTEXT);
        let face = system_color(COLOR_BTNFACE);
        let accent = Accent::highlight();
        Self {
            base: window,
            page: window,
            field: window,
            raised: window,
            text,
            text_secondary: system_color(COLOR_GRAYTEXT),
            text_tertiary: system_color(COLOR_GRAYTEXT),
            divider: text,
            stroke: system_color(COLOR_BTNTEXT),
            stroke_strong: text,
            wash: accent.base,
            selected: accent.base,
            track: face,
            bar: text,
            accent,
            danger: text,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
    Contrast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub palette: Palette,
    pub mode: Mode,
}

thread_local! {
    static FORCED_DARK: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn force_dark_theme(dark: Option<bool>) {
    FORCED_DARK.with(|forced| forced.set(dark));
}

fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Taskbar {
    #[default]
    Dark,
    Light,
    Contrast {
        text: Rgb,
        dim: Rgb,
    },
}

impl Taskbar {
    pub fn of(theme: &Theme) -> Self {
        match theme.mode {
            Mode::Contrast => Self::Contrast {
                text: theme.palette.text,
                dim: theme.palette.text_secondary,
            },
            Mode::Light | Mode::Dark if system_uses_dark_theme() => Self::Dark,
            Mode::Light | Mode::Dark => Self::Light,
        }
    }
}

impl Theme {
    pub fn detect() -> Self {
        let mode = if high_contrast() {
            Mode::Contrast
        } else if FORCED_DARK
            .with(Cell::get)
            .unwrap_or_else(apps_use_dark_theme)
        {
            Mode::Dark
        } else {
            Mode::Light
        };
        let palette = match mode {
            Mode::Contrast => Palette::contrast(),
            Mode::Dark => Palette::dark(),
            Mode::Light => Palette::light(),
        };
        Self { palette, mode }
    }

    pub fn is_dark(&self) -> bool {
        self.mode == Mode::Dark
    }

    pub fn is_contrast(&self) -> bool {
        self.mode == Mode::Contrast
    }
}
