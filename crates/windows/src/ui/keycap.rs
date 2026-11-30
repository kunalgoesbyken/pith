use pith_core::{Chord, KeyAction, Keymap};
use windows::Win32::Foundation::RECT;

use super::canvas::{Align, Canvas, Text, measure};
use super::metrics::{Role, S1, S2, Scale, rect, width};
use super::shape::Corner;
use super::theme::{Palette, Rgb};

pub const KEYCAP_HEIGHT: i32 = 24;
const KEYCAP_LIP: i32 = 2;
const KEYCAP_PAD: i32 = S2;
const KEYCAP_MIN: i32 = 24;
const KEYCAP_GAP: i32 = S1;
const COLUMN_GAP: i32 = S2;

pub fn key_labels(chord: &str) -> impl Iterator<Item = &str> {
    chord.split('+')
}

fn cap_width(scale: Scale, label: &str) -> i32 {
    let style = Text::new(Role::Caption, Rgb::BLACK);
    let label_width = measure(scale, label, style, 0).0;
    (label_width + 2 * scale.px(KEYCAP_PAD)).max(scale.px(KEYCAP_MIN))
}

pub fn keycaps_width<'a>(scale: Scale, labels: impl Iterator<Item = &'a str>) -> i32 {
    let widths: Vec<i32> = labels.map(|label| cap_width(scale, label)).collect();
    let gaps = widths.len().saturating_sub(1) as i32 * scale.px(KEYCAP_GAP);
    widths.iter().sum::<i32>() + gaps
}

pub fn keycap(
    canvas: &Canvas,
    (scale, palette): (Scale, &Palette),
    origin: (i32, i32),
    label: &str,
) -> i32 {
    let style = Text::new(Role::Caption, palette.text).aligned(Align::Center);
    let width = cap_width(scale, label);
    let bounds = rect(origin.0, origin.1, width, scale.px(KEYCAP_HEIGHT));
    let face = RECT {
        bottom: bounds.bottom - scale.px(KEYCAP_LIP),
        ..bounds
    };
    canvas.fill_shape(canvas.shape(bounds, Corner::Control), palette.stroke);
    let key = canvas.shape(face, Corner::Control);
    canvas.card(key, palette.field, palette.stroke);
    canvas.text(face, label, style);
    width
}

pub fn keycaps<'a>(
    canvas: &Canvas,
    look: (Scale, &Palette),
    origin: (i32, i32),
    labels: impl Iterator<Item = &'a str>,
) -> i32 {
    let (scale, _) = look;
    let mut x = origin.0;
    for label in labels {
        x += keycap(canvas, look, (x, origin.1), label) + scale.px(KEYCAP_GAP);
    }
    (x - scale.px(KEYCAP_GAP) - origin.0).max(0)
}

pub fn key_columns_height(scale: Scale) -> i32 {
    scale.px(KEYCAP_HEIGHT + COLUMN_GAP + Role::Caption.line())
}

pub fn paint_key_columns<'a>(
    canvas: &Canvas,
    look: (Scale, &Palette),
    bounds: RECT,
    columns: impl ExactSizeIterator<Item = (&'a str, &'a str)>,
) {
    let (scale, palette) = look;
    let each = width(bounds) / columns.len().max(1) as i32;
    let caption_top = bounds.top + scale.px(KEYCAP_HEIGHT + COLUMN_GAP);
    let style = Text::new(Role::Caption, palette.text_secondary);
    for (index, (chord, caption)) in columns.enumerate() {
        let left = bounds.left + index as i32 * each;
        keycaps(canvas, look, (left, bounds.top), key_labels(chord));
        let area = rect(left, caption_top, each, scale.px(Role::Caption.line()));
        canvas.text(area, caption, style);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHint {
    pub action: KeyAction,
    pub chord: String,
}

impl KeyHint {
    pub fn caption(&self, tried: bool) -> &'static str {
        match (self.action, tried) {
            (KeyAction::AcceptAll, false) => "keeps the suggestion",
            (KeyAction::AcceptAll, true) => "\u{2713} kept the suggestion",
            (KeyAction::AcceptWord, false) => "keeps one word",
            (KeyAction::AcceptWord, true) => "\u{2713} kept one word",
            (_, false) => "hides it",
            (_, true) => "\u{2713} hid it",
        }
    }
}

pub fn key_hints(keymap: &Keymap) -> Vec<KeyHint> {
    [
        (KeyAction::AcceptAll, keymap.accept_all.first()),
        (KeyAction::AcceptWord, keymap.accept_word.first()),
        (KeyAction::Dismiss, Some(&Chord::ESCAPE)),
    ]
    .into_iter()
    .filter_map(|(action, chord)| {
        chord.map(|chord| KeyHint {
            action,
            chord: chord.label(),
        })
    })
    .collect()
}
