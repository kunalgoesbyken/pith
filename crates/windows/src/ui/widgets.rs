use pith_core::blend;
use windows::Win32::Foundation::RECT;

use super::canvas::{Align, Canvas, Text};
use super::control::{
    ChipState, FOCUS_MARGIN, Interaction, Seam, Surface, TOGGLE_HEIGHT, TOGGLE_WIDTH, Tone,
    accent_fill, button_width, draw_button, wash_fill,
};
use super::metrics::{
    FOCUS_RING, RADIUS_CONTROL, Role, S1, S3, STROKE, Scale, height, inset, rect, square, width,
};
use super::shape::{Corner, Shape};
use super::theme::Rgb;

const KNOB: i32 = 12;
const SEGMENT_PAD: i32 = 2;
pub const NAV_PAD: i32 = S3;
const NAV_ICON: i32 = 16;
const NAV_ICON_GAP: i32 = S3;
const NAV_HOVER_WASH: u32 = 150;
const NAV_TICK_WIDTH: i32 = 3;
const NAV_TICK_HEIGHT: i32 = 16;
const RECORDING_RULE: i32 = 2;
const DISABLED_ALPHA: u32 = 128;
const TRACK_HEIGHT: i32 = 4;
const THUMB: i32 = 16;

pub(super) fn focus_ring(canvas: &Canvas, scale: Scale, shape: Shape, color: Rgb) {
    let halo = shape.inset(-scale.px(FOCUS_MARGIN));
    canvas.stroke_shape(halo, color, scale.px(FOCUS_RING));
}

fn faded(color: Rgb, backdrop: Rgb, disabled: bool) -> Rgb {
    if disabled {
        blend(color, backdrop, DISABLED_ALPHA)
    } else {
        color
    }
}

fn nav_hover(surface: &Surface) -> Rgb {
    let palette = &surface.theme.palette;
    if surface.theme.is_contrast() {
        return palette.wash;
    }
    blend(palette.selected, surface.backdrop, NAV_HOVER_WASH)
}

pub fn draw_toggle(canvas: &Canvas, surface: &Surface, bounds: RECT, on: bool, state: Interaction) {
    let scale = surface.scale;
    let palette = &surface.theme.palette;
    let pill_height = scale.px(TOGGLE_HEIGHT);
    let left = bounds.left + scale.px(FOCUS_MARGIN);
    let top = bounds.top + (height(bounds) - pill_height) / 2;
    let body = rect(left, top, scale.px(TOGGLE_WIDTH), pill_height);
    let pill = canvas.shape(body, Corner::Pill);
    let fade = |color| faded(color, surface.backdrop, state.disabled);
    if on {
        canvas.fill_shape(pill, fade(accent_fill(palette, state)));
    } else {
        if let Some(wash) = wash_fill(palette, state).filter(|_| !state.disabled) {
            canvas.fill_shape(pill, wash);
        }
        canvas.stroke_shape(pill, fade(palette.stroke_strong), scale.px(STROKE));
    }
    let travel = scale.px(S1 + KNOB / 2);
    let knob_x = if on {
        body.right - travel
    } else {
        body.left + travel
    };
    let knob = square((knob_x, top + pill_height / 2), scale.px(KNOB));
    let knob_color = if on {
        palette.accent.on
    } else {
        palette.stroke_strong
    };
    canvas.fill_shape(canvas.shape(knob, Corner::Pill), fade(knob_color));
    if state.focused {
        focus_ring(canvas, scale, pill, palette.accent.base);
    }
}

fn segment_track(canvas: &Canvas, scale: Scale, bounds: RECT, seam: Seam) -> Shape {
    let reach = scale.px(RADIUS_CONTROL);
    let joined = RECT {
        left: bounds.left - if seam.joins_before() { reach } else { 0 },
        right: bounds.right + if seam.joins_after() { reach } else { 0 },
        ..bounds
    };
    canvas.shape(joined, Corner::Control)
}

pub fn draw_segment(
    canvas: &Canvas,
    surface: &Surface,
    bounds: RECT,
    (selected, label, seam): (bool, &str, Seam),
    state: Interaction,
) {
    let scale = surface.scale;
    let theme = &surface.theme;
    let palette = &theme.palette;
    let contrast = theme.is_contrast();
    let track = segment_track(canvas, scale, bounds, seam);
    canvas.clipped(bounds, || {
        canvas.fill_shape(track, palette.track);
        if contrast {
            canvas.stroke_shape(track, palette.stroke, scale.px(STROKE));
        }
    });
    let piece = canvas
        .shape(bounds, Corner::Control)
        .inset(scale.px(SEGMENT_PAD));
    let engaged = selected || state.hot || state.pressed;
    let (role, fill, text) = match (selected, state.disabled) {
        (true, true) => (
            Role::BodyStrong,
            Some(palette.raised),
            palette.text_secondary,
        ),
        (true, false) if contrast => (
            Role::BodyStrong,
            Some(palette.accent.base),
            palette.accent.on,
        ),
        (true, false) => (Role::BodyStrong, Some(palette.raised), palette.text),
        (false, true) => (Role::Body, None, palette.text_secondary),
        (false, false) => {
            let fill = state.pressed.then_some(palette.selected);
            let ink = if engaged {
                palette.text
            } else {
                palette.text_secondary
            };
            (Role::Body, fill, ink)
        }
    };
    if let Some(fill) = fill {
        canvas.fill_shape(piece, fill);
        if selected && !contrast {
            canvas.stroke_shape(piece, palette.stroke, scale.px(STROKE));
        }
    }
    canvas.text(bounds, label, Text::new(role, text).aligned(Align::Center));
    if state.focused {
        focus_ring(canvas, scale, piece, palette.accent.base);
    }
}

pub fn draw_nav(
    canvas: &Canvas,
    surface: &Surface,
    bounds: RECT,
    (selected, label, icon): (bool, &str, char),
    state: Interaction,
) {
    let scale = surface.scale;
    let theme = &surface.theme;
    let palette = &theme.palette;
    let shape = canvas.shape(bounds, Corner::Control);
    let hovered = state.hot || state.pressed;
    if selected {
        canvas.fill_shape(shape, palette.selected);
        let tick = rect(
            bounds.left,
            bounds.top + (height(bounds) - scale.px(NAV_TICK_HEIGHT)) / 2,
            scale.px(NAV_TICK_WIDTH),
            scale.px(NAV_TICK_HEIGHT),
        );
        canvas.fill_shape(canvas.shape(tick, Corner::Bar), palette.accent.base);
    } else if hovered {
        canvas.fill_shape(shape, nav_hover(surface));
    }
    let engaged = selected || hovered;
    let ink = if engaged && theme.is_contrast() {
        palette.accent.on
    } else {
        palette.text
    };
    let icon_ink = if engaged { ink } else { palette.text_secondary };
    let icon_bounds = rect(
        bounds.left + scale.px(NAV_PAD),
        bounds.top + (height(bounds) - scale.px(NAV_ICON)) / 2,
        scale.px(NAV_ICON),
        scale.px(NAV_ICON),
    );
    canvas.text(
        icon_bounds,
        &icon.to_string(),
        Text::new(Role::Icon, icon_ink).aligned(Align::Center),
    );
    let role = if selected {
        Role::BodyStrong
    } else {
        Role::Body
    };
    let text_area = RECT {
        left: icon_bounds.right + scale.px(NAV_ICON_GAP),
        right: bounds.right - scale.px(NAV_PAD),
        ..bounds
    };
    canvas.text(text_area, label, Text::new(role, ink));
    if state.focused {
        canvas.stroke_shape(shape, palette.accent.base, scale.px(FOCUS_RING));
    }
}

pub fn chip_width(scale: Scale, label: &str) -> i32 {
    button_width(scale, label, Tone::Standard)
}

pub fn draw_chip(
    canvas: &Canvas,
    surface: &Surface,
    bounds: RECT,
    (chip, label): (ChipState, &str),
    state: Interaction,
) {
    let scale = surface.scale;
    let palette = &surface.theme.palette;
    if chip == ChipState::Keys {
        draw_button(canvas, surface, bounds, (Tone::Standard, label), state);
        return;
    }
    let body = inset(bounds, scale.px(FOCUS_MARGIN));
    let shape = canvas.shape(body, Corner::Control);
    let recording = chip == ChipState::Recording;
    if let Some(wash) = wash_fill(palette, state) {
        canvas.fill_shape(shape, wash);
    }
    let (edge, text) = if recording {
        (palette.stroke_strong, palette.text)
    } else {
        (palette.stroke, palette.text_secondary)
    };
    if recording {
        canvas.stroke_shape(shape, edge, scale.px(STROKE));
        let rule = scale.px(RECORDING_RULE);
        let reach = scale.px(RADIUS_CONTROL);
        let underline = rect(
            body.left + reach,
            body.bottom - rule,
            width(body) - 2 * reach,
            rule,
        );
        canvas.fill(underline, palette.accent.base);
    } else {
        canvas.dash_shape(shape, edge, scale.px(STROKE));
    }
    canvas.text(
        body,
        label,
        Text::new(Role::Body, text).aligned(Align::Center),
    );
    if state.focused && !recording {
        focus_ring(canvas, scale, shape, palette.accent.base);
    }
}

fn thumb_radius(scale: Scale) -> i32 {
    scale.px(THUMB) / 2
}

fn slider_reach(scale: Scale) -> i32 {
    thumb_radius(scale) + scale.px(FOCUS_MARGIN)
}

pub fn slider_fraction_at(scale: Scale, span: i32, x: i32) -> f32 {
    let reach = slider_reach(scale);
    let travel = (span - 2 * reach).max(1);
    ((x - reach) as f32 / travel as f32).clamp(0.0, 1.0)
}

pub fn draw_slider(
    canvas: &Canvas,
    surface: &Surface,
    bounds: RECT,
    fraction: f32,
    state: Interaction,
) {
    let scale = surface.scale;
    let palette = &surface.theme.palette;
    let reach = slider_reach(scale);
    let middle = bounds.top + height(bounds) / 2;
    let track_height = scale.px(TRACK_HEIGHT);
    let track = RECT {
        left: bounds.left + reach,
        right: bounds.right - reach,
        top: middle - track_height / 2,
        bottom: middle - track_height / 2 + track_height,
    };
    canvas.fill_shape(canvas.shape(track, Corner::Bar), palette.track);
    let center = (
        track.left + (fraction * width(track) as f32).round() as i32,
        middle,
    );
    let filled = RECT {
        right: center.0,
        ..track
    };
    canvas.fill_shape(canvas.shape(filled, Corner::Bar), palette.accent.base);
    let thumb = canvas.shape(square(center, scale.px(THUMB)), Corner::Pill);
    let fill = if state.pressed {
        palette.wash
    } else {
        palette.raised
    };
    canvas.card(thumb, fill, palette.stroke_strong);
    if state.focused {
        focus_ring(canvas, scale, thumb, palette.accent.base);
    }
}
