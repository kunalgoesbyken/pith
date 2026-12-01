use windows::Win32::Foundation::{HINSTANCE, HWND, RECT};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BS_NOTIFY, BS_OWNERDRAW, CreateWindowExW, HMENU, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CTLCOLORBTN,
    WM_CTLCOLORSTATIC, WS_CHILD, WS_GROUP, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

use super::backdrop::erase_like_parent;
use super::canvas::{Align, Canvas, Text, measure, paint};
use super::hover;
use super::metrics::{
    FOCUS_GAP, FOCUS_RING, Role, S2, S3, S4, STROKE, Scale, height, inset, origin, width,
};
use super::phase::Phase;
use super::shape::Corner;
use super::skin;
use super::theme::{HOVER_ALPHA, PRESSED_ALPHA, Palette, Rgb, Theme, mix};
use super::widgets;
use crate::system::wide::wide;

pub const TOGGLE_WIDTH: i32 = 40;
pub const TOGGLE_HEIGHT: i32 = 22;
pub const BUTTON_HEIGHT: i32 = 32;
pub const SLIDER_WIDTH: i32 = 200;
pub const FOCUS_MARGIN: i32 = FOCUS_RING + FOCUS_GAP;
pub const QUIET_PAD: i32 = S2;
const BUTTON_PAD: i32 = S4;
const BUTTON_MIN: i32 = 72;
const SEGMENT_MIN: i32 = 72;
const SS_OWNERDRAW: u32 = 0x0D;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Standard,
    Primary,
    Quiet,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seam {
    Only,
    First,
    Middle,
    Last,
}

impl Seam {
    pub fn of(index: usize, count: usize) -> Self {
        match (index, count) {
            (_, 0 | 1) => Self::Only,
            (0, _) => Self::First,
            (last, count) if last + 1 == count => Self::Last,
            _ => Self::Middle,
        }
    }

    pub fn joins_before(self) -> bool {
        matches!(self, Self::Middle | Self::Last)
    }

    pub fn joins_after(self) -> bool {
        matches!(self, Self::First | Self::Middle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipState {
    Keys,
    Empty,
    Recording,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look<'a> {
    Toggle {
        on: bool,
    },
    Segment {
        selected: bool,
        label: &'a str,
        seam: Seam,
    },
    Button {
        tone: Tone,
        label: &'a str,
    },
    Nav {
        selected: bool,
        label: &'a str,
        icon: char,
    },
    Chip {
        state: ChipState,
        label: &'a str,
    },
    Slider {
        fraction: f32,
    },
}

impl Look<'_> {
    fn on(&self) -> bool {
        match *self {
            Look::Toggle { on } => on,
            Look::Segment { selected, .. } | Look::Nav { selected, .. } => selected,
            Look::Button { .. } | Look::Chip { .. } | Look::Slider { .. } => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    pub theme: Theme,
    pub scale: Scale,
    pub backdrop: Rgb,
}

#[derive(Clone, Copy)]
pub(super) struct Interaction {
    pub hot: bool,
    pub pressed: bool,
    pub focused: bool,
    pub disabled: bool,
    pub phase: Phase,
}

impl Interaction {
    fn of(item: &DRAWITEMSTRUCT, on: bool) -> Self {
        let hot = hover::is_hot(item.hwndItem);
        Self {
            hot,
            pressed: item.itemState.0 & ODS_SELECTED.0 != 0,
            focused: item.itemState.0 & ODS_FOCUS.0 != 0
                && item.itemState.0 & ODS_NOFOCUSRECT.0 == 0,
            disabled: item.itemState.0 & ODS_DISABLED.0 != 0,
            phase: {
                let (hot, on) = super::motion::phase(item.hwndItem, hot, on);
                Phase { hot, on }
            },
        }
    }
}

struct Fill {
    fill: Rgb,
    stroke: Option<Rgb>,
    text: Rgb,
}

pub(super) fn tint_fill(palette: &Palette, backdrop: Rgb, state: Interaction) -> Rgb {
    if state.pressed {
        return palette.tint(backdrop, PRESSED_ALPHA);
    }
    let hovered = palette.tint(backdrop, HOVER_ALPHA);
    mix(backdrop, hovered, state.phase.hot)
}

pub(super) fn accent_fill(palette: &Palette, state: Interaction) -> Rgb {
    let accent = &palette.accent;
    if state.pressed {
        return accent.pressed;
    }
    mix(accent.base, accent.hover, state.phase.hot)
}

fn appearance(surface: &Surface, tone: Tone, state: Interaction) -> Fill {
    let theme = &surface.theme;
    let palette = &theme.palette;
    let engaged = theme.is_contrast() && (state.hot || state.pressed);
    if engaged && !state.disabled {
        return Fill {
            fill: palette.accent.base,
            stroke: None,
            text: palette.accent.on,
        };
    }
    let fill = if state.disabled {
        surface.backdrop
    } else {
        tint_fill(palette, surface.backdrop, state)
    };
    let text = if state.disabled {
        palette.text_secondary
    } else {
        palette.text
    };
    match tone {
        Tone::Primary if !state.disabled => Fill {
            fill: accent_fill(palette, state),
            stroke: None,
            text: palette.accent.on,
        },
        Tone::Quiet => Fill {
            fill,
            stroke: None,
            text,
        },
        Tone::Danger => Fill {
            fill,
            stroke: Some(danger_outline(surface)),
            text: if state.disabled { text } else { palette.danger },
        },
        Tone::Standard | Tone::Primary => Fill {
            fill,
            stroke: Some(palette.stroke_strong),
            text,
        },
    }
}

fn danger_outline(surface: &Surface) -> Rgb {
    let palette = &surface.theme.palette;
    if surface.theme.is_contrast() {
        palette.stroke
    } else {
        palette.danger
    }
}

pub(super) fn draw_button(
    canvas: &Canvas,
    surface: &Surface,
    bounds: RECT,
    (tone, label): (Tone, &str),
    state: Interaction,
) {
    let scale = surface.scale;
    let body = inset(bounds, scale.px(FOCUS_MARGIN));
    let shape = canvas.shape(body, Corner::Control);
    let look = appearance(surface, tone, state);
    canvas.fill_shape(shape, look.fill);
    if let Some(stroke) = look.stroke {
        canvas.stroke_shape(shape, stroke, scale.px(STROKE));
    }
    let style = Text::new(Role::Body, look.text).aligned(Align::Center);
    canvas.text(body, label, style);
    if state.focused {
        let accent = surface.theme.palette.accent.base;
        widgets::focus_ring(canvas, scale, shape, accent);
    }
}

pub fn draw(item: &DRAWITEMSTRUCT, surface: &Surface, look: Look) {
    let state = Interaction::of(item, look.on());
    let local = origin(item.rcItem);
    paint(
        item.hDC,
        item.rcItem,
        surface.scale,
        surface.backdrop,
        |canvas| {
            canvas.clear(surface.backdrop);
            match look {
                Look::Toggle { .. } => widgets::draw_toggle(canvas, surface, local, state),
                Look::Segment {
                    selected,
                    label,
                    seam,
                } => widgets::draw_segment(canvas, surface, local, (selected, label, seam), state),
                Look::Button { tone, label } => {
                    draw_button(canvas, surface, local, (tone, label), state);
                }
                Look::Nav {
                    selected,
                    label,
                    icon,
                } => widgets::draw_nav(canvas, surface, local, (selected, label, icon), state),
                Look::Chip { state: chip, label } => {
                    widgets::draw_chip(canvas, surface, local, (chip, label), state);
                }
                Look::Slider { fraction } => {
                    widgets::draw_slider(canvas, surface, local, fraction, state);
                }
            }
        },
    );
}

pub fn paint_backdrop(item: &DRAWITEMSTRUCT, surface: &Surface, draw: impl FnOnce(&Canvas, RECT)) {
    let local = origin(item.rcItem);
    paint(
        item.hDC,
        item.rcItem,
        surface.scale,
        surface.backdrop,
        |canvas| {
            canvas.clear(surface.backdrop);
            draw(canvas, local);
        },
    );
}

pub fn toggle_width(scale: Scale) -> i32 {
    scale.px(TOGGLE_WIDTH)
}

pub fn button_width(scale: Scale, label: &str, tone: Tone) -> i32 {
    let style = Text::new(Role::Body, Rgb::BLACK);
    let pad = match tone {
        Tone::Quiet => QUIET_PAD,
        _ => BUTTON_PAD,
    };
    let wanted = measure(scale, label, style, 0).0 + 2 * scale.px(pad);
    match tone {
        Tone::Quiet => wanted,
        _ => wanted.max(scale.px(BUTTON_MIN)),
    }
}

pub fn segment_width<'a>(scale: Scale, labels: impl Iterator<Item = &'a str>) -> i32 {
    let style = Text::new(Role::BodyStrong, Rgb::BLACK);
    labels
        .map(|label| measure(scale, label, style, 0).0 + 2 * scale.px(S3))
        .fold(scale.px(SEGMENT_MIN), i32::max)
}

pub fn expand(visual: RECT, scale: Scale) -> RECT {
    inset(visual, -scale.px(FOCUS_MARGIN))
}

pub struct Parent {
    pub hwnd: HWND,
    pub instance: HINSTANCE,
}

impl Parent {
    pub fn child(
        &self,
        class: PCWSTR,
        text: &str,
        style: u32,
        id: i32,
        bounds: RECT,
    ) -> windows::core::Result<HWND> {
        let text = wide(text);
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(text.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                bounds.left,
                bounds.top,
                width(bounds),
                height(bounds),
                Some(self.hwnd),
                Some(HMENU(id as isize as _)),
                Some(self.instance),
                None,
            )
        }
    }

    fn native(&self, id: i32, name: &str, style: u32, bounds: RECT) -> windows::core::Result<HWND> {
        let button = self.child(
            w!("BUTTON"),
            name,
            style | BS_NOTIFY as u32 | WS_TABSTOP.0,
            id,
            bounds,
        )?;
        hover::attach(button);
        Ok(button)
    }

    pub fn button(&self, id: i32, name: &str, bounds: RECT) -> windows::core::Result<HWND> {
        let button = self.native(id, name, BS_OWNERDRAW as u32 | WS_GROUP.0, bounds)?;
        erase_like_parent(button, WM_CTLCOLORBTN);
        Ok(button)
    }

    pub fn check(&self, id: i32, name: &str, bounds: RECT) -> windows::core::Result<HWND> {
        let button = self.native(id, name, BS_OWNERDRAW as u32 | WS_GROUP.0, bounds)?;
        skin::attach(button, skin::Kind::Check);
        Ok(button)
    }

    pub fn radio(
        &self,
        id: i32,
        name: &str,
        bounds: RECT,
        first_in_group: bool,
    ) -> windows::core::Result<HWND> {
        let group = if first_in_group { WS_GROUP.0 } else { 0 };
        let button = self.native(id, name, BS_OWNERDRAW as u32 | group, bounds)?;
        skin::attach(button, skin::Kind::Radio);
        Ok(button)
    }

    pub fn label(&self, id: i32, text: &str, bounds: RECT) -> windows::core::Result<HWND> {
        let label = self.child(w!("STATIC"), text, SS_OWNERDRAW, id, bounds)?;
        erase_like_parent(label, WM_CTLCOLORSTATIC);
        Ok(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::force_dark_theme;
    use pith_core::contrast;

    const NON_TEXT_CONTRAST: f32 = 3.0;
    const AT_REST: Interaction = Interaction {
        hot: false,
        pressed: false,
        focused: false,
        disabled: false,
        phase: Phase { hot: 0.0, on: 0.0 },
    };

    #[test]
    fn settled_phase_gives_the_static_fills() {
        for dark in [false, true] {
            force_dark_theme(Some(dark));
            let theme = Theme::detect();
            let palette = theme.palette;
            let surface = Surface {
                theme,
                scale: Scale(96),
                backdrop: palette.page,
            };
            let rest = appearance(&surface, Tone::Standard, AT_REST);
            assert_eq!(rest.fill, palette.page);
            let hot = Interaction {
                hot: true,
                phase: Phase::settled(true, false),
                ..AT_REST
            };
            let look = appearance(&surface, Tone::Standard, hot);
            assert_eq!(look.fill, palette.tint(palette.page, HOVER_ALPHA));
            let primary = appearance(&surface, Tone::Primary, hot);
            assert_eq!(primary.fill, palette.accent.hover);
        }
        force_dark_theme(None);
    }

    #[test]
    fn button_borders_reach_non_text_contrast_in_light_and_dark() {
        for dark in [false, true] {
            force_dark_theme(Some(dark));
            let theme = Theme::detect();
            let palette = theme.palette;
            for backdrop in [palette.page, palette.field, palette.base] {
                let surface = Surface {
                    theme,
                    scale: Scale(96),
                    backdrop,
                };
                for tone in [Tone::Standard, Tone::Danger] {
                    let border = appearance(&surface, tone, AT_REST).stroke.unwrap();
                    let ratio = contrast(border, backdrop);
                    assert!(
                        ratio >= NON_TEXT_CONTRAST,
                        "dark {dark} {tone:?} {backdrop:?}: {ratio}"
                    );
                }
            }
        }
        force_dark_theme(None);
    }
}
