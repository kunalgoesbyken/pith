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
use pith_core::{CHANNEL_MAX, Scheme, blend};

use crate::system::registry::{apps_use_dark_theme, system_uses_dark_theme};

pub const HOVER_ALPHA: u32 = 14;
pub const SELECTED_ALPHA: u32 = 26;
pub const PRESSED_ALPHA: u32 = 38;

const KNOB_ON: Rgb = Rgb(0xFFF8EE);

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

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    blend(
        b,
        a,
        (t.clamp(0.0, 1.0) * CHANNEL_MAX as f32).round() as u32,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    pub base: Rgb,
    pub hover: Rgb,
    pub pressed: Rgb,
    pub on: Rgb,
}

impl Accent {
    const ORANGE: Self = Self {
        base: Rgb(0xDD6528),
        hover: Rgb(0xE4743A),
        pressed: Rgb(0xD4601F),
        on: Rgb(0x1C1814),
    };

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
struct Flat {
    tint: Rgb,
    track: Rgb,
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
    pub bar: Rgb,
    pub accent: Accent,
    pub knob_on: Rgb,
    pub danger: Rgb,
    flat: Option<Flat>,
}

impl Palette {
    pub fn tint(&self, backdrop: Rgb, alpha: u32) -> Rgb {
        self.flat
            .map_or_else(|| blend(self.text, backdrop, alpha), |flat| flat.tint)
    }

    pub fn track(&self, backdrop: Rgb) -> Rgb {
        self.flat
            .map_or_else(|| self.tint(backdrop, HOVER_ALPHA), |flat| flat.track)
    }

    fn light() -> Self {
        let scheme = Scheme::LIGHT;
        Self {
            base: Rgb(0xF1ECE2),
            page: scheme.page,
            field: scheme.surface,
            raised: scheme.surface,
            text: scheme.text,
            text_secondary: Rgb(0x52493D),
            text_tertiary: Rgb(0x6B6457),
            divider: Rgb(0xE6E0D3),
            stroke: scheme.edge,
            stroke_strong: Rgb(0x807767),
            bar: Rgb(0x938E86),
            accent: Accent::ORANGE,
            knob_on: KNOB_ON,
            danger: Rgb(0xB42318),
            flat: None,
        }
    }

    fn dark() -> Self {
        let scheme = Scheme::DARK;
        Self {
            base: Rgb(0x1B1916),
            page: scheme.page,
            field: scheme.surface,
            raised: Rgb(0x403C37),
            text: scheme.text,
            text_secondary: scheme.text_secondary,
            text_tertiary: Rgb(0x9A9386),
            divider: Rgb(0x353129),
            stroke: scheme.edge,
            stroke_strong: Rgb(0x7D766A),
            bar: Rgb(0x77736C),
            accent: Accent::ORANGE,
            knob_on: KNOB_ON,
            danger: Rgb(0xF4877B),
            flat: None,
        }
    }

    fn contrast() -> Self {
        let window = system_color(COLOR_WINDOW);
        let text = system_color(COLOR_WINDOWTEXT);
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
            bar: text,
            accent,
            knob_on: accent.on,
            danger: text,
            flat: Some(Flat {
                tint: accent.base,
                track: system_color(COLOR_BTNFACE),
            }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use pith_core::contrast;

    const TEXT_CONTRAST: f32 = 4.5;
    const NON_TEXT_CONTRAST: f32 = 3.0;

    fn palettes() -> [(&'static str, Palette); 2] {
        [("light", Palette::light()), ("dark", Palette::dark())]
    }

    #[test]
    fn text_tokens_reach_aa_on_every_surface() {
        for (name, palette) in palettes() {
            for surface in [palette.page, palette.base, palette.field] {
                for (token, color) in [
                    ("text", palette.text),
                    ("text_secondary", palette.text_secondary),
                    ("text_tertiary", palette.text_tertiary),
                    ("danger", palette.danger),
                ] {
                    let ratio = contrast(color, surface);
                    assert!(
                        ratio >= TEXT_CONTRAST,
                        "{name} {token} on {surface:?}: {ratio}"
                    );
                }
            }
        }
    }

    #[test]
    fn strokes_and_accent_reach_non_text_contrast() {
        for (name, palette) in palettes() {
            for surface in [palette.page, palette.base, palette.field] {
                let ratio = contrast(palette.stroke_strong, surface);
                assert!(
                    ratio >= NON_TEXT_CONTRAST,
                    "{name} stroke_strong on {surface:?}: {ratio}"
                );
            }
            for surface in [palette.page, palette.field] {
                let ratio = contrast(palette.accent.base, surface);
                assert!(
                    ratio >= NON_TEXT_CONTRAST,
                    "{name} accent on {surface:?}: {ratio}"
                );
            }
        }
    }

    #[test]
    fn labels_on_accent_reach_aa() {
        for (name, palette) in palettes() {
            let accent = palette.accent;
            for fill in [accent.base, accent.hover, accent.pressed] {
                let ratio = contrast(accent.on, fill);
                assert!(ratio >= TEXT_CONTRAST, "{name} {fill:?}: {ratio}");
            }
            let knob = contrast(palette.knob_on, accent.base);
            assert!(knob >= NON_TEXT_CONTRAST, "{name} knob: {knob}");
        }
    }

    #[test]
    fn mix_hits_both_ends_and_clamps() {
        let (a, b) = (Rgb(0x25221E), Rgb(0xDD6528));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, -3.0), a);
        assert_eq!(mix(a, b, 7.0), b);
    }

    #[test]
    fn tints_follow_ink_over_any_backdrop() {
        let palette = Palette::dark();
        for backdrop in [palette.page, palette.base, palette.field] {
            let hover = palette.tint(backdrop, HOVER_ALPHA);
            let pressed = palette.tint(backdrop, PRESSED_ALPHA);
            assert!(contrast(hover, backdrop) > 1.0);
            assert!(contrast(pressed, backdrop) > contrast(hover, backdrop));
        }
    }
}
