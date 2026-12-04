use pith_core::blend;
use windows::Win32::Foundation::RECT;

use super::canvas::{Align, Canvas, Text};
use super::control::{
    ChipState, FOCUS_MARGIN, Interaction, Seam, Surface, TOGGLE_HEIGHT, TOGGLE_WIDTH, Tone,
    accent_fill, button_width, draw_button, tint_fill,
};
use super::metrics::{
    FOCUS_RING, RADIUS_CONTROL, RADIUS_KEY, Role, S3, STROKE, Scale, height, inset, rect, square,
    width,
};
use super::shape::{Corner, Shape};
use super::theme::{HOVER_ALPHA, PRESSED_ALPHA, Rgb, SELECTED_ALPHA, mix};

const KNOB: i32 = 16;
const KNOB_INSET: i32 = 3;
const SEGMENT_PAD: i32 = 2;
pub const NAV_PAD: i32 = S3;
const NAV_ICON: i32 = 16;
const NAV_ICON_GAP: i32 = S3;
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

fn lerp(from: i32, to: i32, t: f32) -> i32 {
    from + ((to - from) as f32 * t).round() as i32
}

pub fn draw_toggle(canvas: &Canvas, surface: &Surface, bounds: RECT, state: Interaction) {
    let scale = surface.scale;
    let palette = &surface.theme.palette;
    let on = state.phase.on;
    let pill_height = scale.px(TOGGLE_HEIGHT);
    let left = bounds.left + scale.px(FOCUS_MARGIN);
    let top = bounds.top + (height(bounds) - pill_height) / 2;
    let body = rect(left, top, scale.px(TOGGLE_WIDTH), pill_height);
    let pill = canvas.shape(body, Corner::Pill);
    let fade = |color| faded(color, surface.backdrop, state.disabled);
    let resting = if state.disabled {
        surface.backdrop
    } else {
        tint_fill(palette, surface.backdrop, state)
    };
    let engaged = accent_fill(palette, state);
    canvas.fill_shape(pill, fade(mix(resting, engaged, on)));
    let edge = mix(palette.stroke_strong, engaged, on);
    canvas.stroke_shape(pill, fade(edge), scale.px(STROKE));
    let travel = scale.px(KNOB_INSET + KNOB / 2);
    let knob_x = lerp(body.left + travel, body.right - travel, on);
    let knob = square((knob_x, top + pill_height / 2), scale.px(KNOB));
    let knob_color = mix(palette.stroke_strong, palette.knob_on, on);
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
    let rail = palette.track(surface.backdrop);
    let track = segment_track(canvas, scale, bounds, seam);
    canvas.clipped(bounds, || {
        canvas.fill_shape(track, rail);
        if contrast {
            canvas.stroke_shape(track, palette.stroke, scale.px(STROKE));
        }
    });
    let piece = canvas
        .shape(bounds, Corner::Control)
        .inset(scale.px(SEGMENT_PAD));
    let engaged = selected || state.hot || state.pressed;
    let chosen = if contrast && !state.disabled {
        palette.accent.base
    } else {
        palette.raised
    };
    let resting = if state.disabled {
        rail
    } else {
        tint_fill(palette, rail, state)
    };
    canvas.fill_shape(piece, mix(resting, chosen, state.phase.on));
    let role = if selected {
        Role::BodyStrong
    } else {
        Role::Body
    };
    let text = match (state.disabled, engaged) {
        (true, _) | (false, false) => palette.text_secondary,
        (false, true) if contrast => palette.accent.on,
        (false, true) => palette.text,
    };
    canvas.text(bounds, label, Text::new(role, text).aligned(Align::Center));
    if state.focused {
        let ring = canvas.shape(bounds, Corner::Control);
        canvas.stroke_shape(ring, palette.accent.base, scale.px(FOCUS_RING));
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
    let visual = inset(bounds, scale.px(FOCUS_MARGIN));
    let shape = canvas.shape(visual, Corner::Control);
    let hovered = state.hot || state.pressed;
    let chosen = palette.tint(surface.backdrop, SELECTED_ALPHA);
    let fill = if selected || state.pressed {
        chosen
    } else {
        mix(
            tint_fill(palette, surface.backdrop, state),
            chosen,
            state.phase.on,
        )
    };
    canvas.fill_shape(shape, fill);
    let tick_height = lerp(0, scale.px(NAV_TICK_HEIGHT), state.phase.on);
    if tick_height > 0 {
        let tick = rect(
            visual.left,
            visual.top + (height(visual) - tick_height) / 2,
            scale.px(NAV_TICK_WIDTH),
            tick_height,
        );
        let color = if theme.is_contrast() {
            palette.accent.on
        } else {
            palette.accent.base
        };
        canvas.fill_shape(canvas.shape(tick, Corner::Bar), color);
    }
    let engaged = selected || hovered;
    let ink = if engaged && theme.is_contrast() {
        palette.accent.on
    } else {
        palette.text
    };
    let icon_ink = if engaged { ink } else { palette.text_secondary };
    let icon_bounds = rect(
        visual.left + scale.px(NAV_PAD),
        visual.top + (height(visual) - scale.px(NAV_ICON)) / 2,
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
        right: visual.right - scale.px(NAV_PAD),
        ..visual
    };
    canvas.text(text_area, label, Text::new(role, ink));
    if state.focused {
        focus_ring(canvas, scale, shape, palette.accent.base);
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
    let shape = canvas.shape(body, Corner::Key);
    let recording = chip == ChipState::Recording;
    canvas.fill_shape(shape, tint_fill(palette, surface.backdrop, state));
    let edge = palette.stroke_strong;
    let text = if recording {
        palette.text
    } else {
        palette.text_secondary
    };
    if recording {
        canvas.stroke_shape(shape, edge, scale.px(STROKE));
        let rule = scale.px(RECORDING_RULE);
        let reach = scale.px(RADIUS_KEY);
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
    canvas.fill_shape(
        canvas.shape(track, Corner::Bar),
        palette.track(surface.backdrop),
    );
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
        palette.tint(palette.raised, PRESSED_ALPHA)
    } else {
        mix(
            palette.raised,
            palette.tint(palette.raised, HOVER_ALPHA),
            state.phase.hot,
        )
    };
    canvas.card(thumb, fill, palette.stroke_strong);
    if state.focused {
        focus_ring(canvas, scale, thumb, palette.accent.base);
    }
}
