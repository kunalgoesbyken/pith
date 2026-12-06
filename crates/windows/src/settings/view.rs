use pith_core::{HISTORY_DAYS, blend, ink, next_word, next_word_alpha};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;

use super::layout::{
    Block, Face, Grip, Layout, Placed, PlacedRow, PlacedSample, SEPARATOR, Voice, strip_rects,
    tile_rects,
};
use super::model::Model;
use crate::text::format::number;
use crate::ui::{
    self, Align, Canvas, Corner, KeyColumn, Look, Rgb, Role, STROKE, Text, height, key_labels,
    keycaps, measure, paint_backdrop, paint_key_columns, paint_mark, rect,
};

fn voice_color(model: &Model, voice: Voice) -> Rgb {
    let palette = &model.theme.palette;
    match voice {
        Voice::Quiet => palette.text_secondary,
        Voice::Alert => palette.danger,
    }
}

fn paint_sample(canvas: &Canvas, model: &Model, placed: &PlacedSample) {
    let palette = &model.theme.palette;
    let scale = model.scale;
    let sample = &placed.sample;
    canvas.card(
        canvas.shape(placed.card, Corner::Control),
        palette.field,
        palette.stroke,
    );
    canvas.text(
        placed.area,
        &sample.typed,
        Text::new(Role::Body, palette.text),
    );
    canvas.fill(placed.caret, palette.accent.base);
    let ghost = ink(Some(palette.text), palette.field, sample.opacity);
    let (first, rest) = sample.ghost.split_at(next_word(&sample.ghost).len());
    let first_alpha = u32::from(next_word_alpha(ghost.alpha));
    let mut left = placed.caret.left;
    for (text, alpha) in [(first, first_alpha), (rest, u32::from(ghost.alpha))] {
        let style = Text::new(Role::Body, blend(ghost.color, palette.field, alpha));
        let run = RECT {
            left,
            ..placed.area
        };
        canvas.text(run, text, style);
        left += measure(scale, text, style, 0).0;
    }
}

fn paint_row(canvas: &Canvas, model: &Model, row: &PlacedRow) {
    let palette = &model.theme.palette;
    let scale = model.scale;
    canvas.fill(row.divider, palette.divider);
    if let Some((bounds, title)) = &row.title {
        canvas.text(*bounds, title, Text::new(Role::Body, palette.text));
    }
    if let Some((bounds, caption, voice)) = &row.caption {
        let style = Text::new(Role::Caption, voice_color(model, *voice)).wrapping();
        canvas.text(*bounds, caption, style);
    }
    for meter in &row.meters {
        let (bounds, label) = &meter.label;
        canvas.text(
            *bounds,
            label,
            Text::new(Role::Caption, palette.text_secondary),
        );
        for (bounds, filled) in &meter.bars {
            let color = if *filled {
                palette.accent.base
            } else {
                palette.stroke
            };
            canvas.fill(*bounds, color);
        }
        let (bounds, word) = &meter.word;
        canvas.text(*bounds, word, Text::new(Role::Caption, palette.text));
    }
    for group in &row.keys {
        keycaps(
            canvas,
            (scale, palette),
            group.origin,
            key_labels(&group.chord),
        );
    }
    for bounds in &row.separators {
        let style = Text::new(Role::Caption, palette.text_secondary).aligned(Align::Center);
        canvas.text(*bounds, SEPARATOR, style);
    }
    if let Some((bounds, value)) = &row.value {
        let style = Text::new(Role::Caption, palette.text).aligned(Align::End);
        canvas.text(*bounds, value, style);
    }
    if let Some((bounds, text)) = &row.status {
        canvas.text(
            *bounds,
            text,
            Text::new(Role::Caption, palette.text_secondary),
        );
    }
    if let Some(sample) = &row.sample {
        paint_sample(canvas, model, sample);
    }
}

fn paint_block(canvas: &Canvas, model: &Model, block: &Block) {
    let palette = &model.theme.palette;
    match block {
        Block::Title(bounds, text) => {
            canvas.text(*bounds, text, Text::new(Role::Title, palette.text));
        }
        Block::Heading(bounds, text) => {
            canvas.text(*bounds, text, Text::new(Role::BodyStrong, palette.text));
        }
        Block::Lead(bounds, text) => {
            let style = Text::new(Role::Body, palette.text_secondary).wrapping();
            canvas.text(*bounds, text, style);
        }
        Block::Note(bounds, text, voice) => {
            let style = Text::new(Role::Caption, voice_color(model, *voice)).wrapping();
            canvas.text(*bounds, text, style);
        }
        Block::Rule(bounds) => canvas.fill(*bounds, palette.divider),
        Block::Card(bounds) => {
            let shape = canvas.shape(*bounds, Corner::Control);
            canvas.card(shape, palette.field, palette.stroke);
        }
        Block::List(rows) => {
            for row in rows {
                paint_row(canvas, model, row);
            }
        }
        Block::Keys(bounds, columns) => {
            let columns: Vec<KeyColumn> = columns
                .iter()
                .map(|(chords, caption)| KeyColumn { chords, caption })
                .collect();
            paint_key_columns(canvas, (model.scale, palette), *bounds, &columns);
        }
    }
}

fn paint_sidebar(canvas: &Canvas, model: &Model, layout: &Layout) {
    let palette = &model.theme.palette;
    canvas.fill(layout.sidebar, palette.base);
    if model.theme.is_contrast() {
        let stroke = model.scale.px(STROKE);
        let edge = rect(
            layout.sidebar.right - stroke,
            layout.sidebar.top,
            stroke,
            height(layout.sidebar),
        );
        canvas.fill(edge, palette.divider);
    }
    paint_mark(canvas, layout.brand, &model.theme);
    let (name, word) = &layout.wordmark;
    canvas.text(*name, word, Text::new(Role::Wordmark, palette.text));
    canvas.fill(layout.group_rule, palette.divider);
    let (label, text) = &layout.group;
    canvas.text(
        *label,
        text,
        Text::new(Role::Caption, palette.text_secondary),
    );
    let (bounds, version) = &layout.version;
    canvas.text(
        *bounds,
        version,
        Text::new(Role::Caption, palette.text_tertiary),
    );
}

pub fn paint_page(canvas: &Canvas, model: &Model) {
    let palette = &model.theme.palette;
    let layout = &model.layout;
    canvas.clear(palette.page);
    for block in &layout.blocks {
        paint_block(canvas, model, block);
    }
    paint_sidebar(canvas, model, layout);
    if let Some(thumb) = layout.thumb {
        let color = match model.grip {
            Grip::Rest => palette.stroke_strong,
            Grip::Hot => palette.text_secondary,
            Grip::Held { .. } => palette.text,
        };
        canvas.fill_shape(canvas.shape(thumb, Corner::Pill), color);
    }
}

fn paint_tile(canvas: &Canvas, model: &Model, local: RECT, (value, caption): (&str, &str)) {
    let palette = &model.theme.palette;
    let rects = tile_rects(model.scale, local);
    canvas.text(rects.number, value, Text::new(Role::Title, palette.text));
    canvas.text(
        rects.caption,
        caption,
        Text::new(Role::Caption, palette.text_secondary),
    );
}

fn paint_strip(
    canvas: &Canvas,
    model: &Model,
    local: RECT,
    caption: &str,
    days: &[u64; HISTORY_DAYS],
) {
    let palette = &model.theme.palette;
    let scale = model.scale;
    let rects = strip_rects(scale, local, days);
    canvas.text(
        rects.caption,
        caption,
        Text::new(Role::Caption, palette.text_secondary),
    );
    let axis = Text::new(Role::Caption, palette.text_tertiary);
    let oldest = format!("{} days ago", number(HISTORY_DAYS as u64));
    canvas.text(rects.axis, &oldest, axis);
    canvas.text(rects.axis, "Today", axis.aligned(Align::End));
    for (index, bar) in rects.bars.iter().enumerate() {
        let today = index + 1 == days.len();
        let color = if today { palette.text } else { palette.bar };
        canvas.fill_shape(canvas.shape(*bar, Corner::Bar), color);
    }
}

fn look(placed: &Placed) -> Option<Look<'_>> {
    let item = &placed.item;
    let label = item.label.as_str();
    match &item.face {
        Face::Toggle => Some(Look::Toggle { on: item.checked }),
        Face::Segment(seam) => Some(Look::Segment {
            selected: item.checked,
            label,
            seam: *seam,
        }),
        Face::Button(tone) => Some(Look::Button { tone: *tone, label }),
        Face::Nav { icon, .. } => Some(Look::Nav {
            selected: item.checked,
            label,
            icon: *icon,
        }),
        Face::Chip(state) => Some(Look::Chip {
            state: *state,
            label,
        }),
        Face::Slider { value, low, high } => Some(Look::Slider {
            fraction: (value - low) as f32 / (high - low).max(1) as f32,
        }),
        Face::Tile(_) | Face::Strip(_) | Face::Field { .. } => None,
    }
}

pub fn draw_item(item: &DRAWITEMSTRUCT, model: &Model) {
    let Some(placed) = model.layout.control(item.CtlID as i32) else {
        return;
    };
    let surface = model.surface(placed.backdrop);
    if let Some(look) = look(placed) {
        ui::draw(item, &surface, look);
        return;
    }
    paint_backdrop(item, &surface, |canvas, local| match &placed.item.face {
        Face::Tile(value) => paint_tile(canvas, model, local, (value, &placed.item.label)),
        Face::Strip(days) => paint_strip(canvas, model, local, &placed.item.label, days),
        _ => {}
    });
}
