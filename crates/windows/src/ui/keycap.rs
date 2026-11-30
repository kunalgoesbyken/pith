use pith_core::{Chord, KeyAction, Keymap, TabAccepts};
use windows::Win32::Foundation::RECT;

use super::canvas::{Align, Canvas, Text, measure};
use super::metrics::{Role, S1, S2, S5, Scale, rect, width};
use super::shape::Corner;
use super::theme::{Palette, Rgb};

pub const KEYCAP_HEIGHT: i32 = 24;
const KEYCAP_LIP: i32 = 2;
const KEYCAP_PAD: i32 = S2;
const KEYCAP_MIN: i32 = 24;
const KEYCAP_GAP: i32 = S1;
const COLUMN_GAP: i32 = S2;
const COLUMN_SPACE: i32 = S5;
const OR: &str = "or";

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

pub struct KeyColumn<'a> {
    pub chords: &'a [String],
    pub caption: &'a str,
}

fn chords_width(scale: Scale, chords: &[String]) -> i32 {
    let ors = chords.len().saturating_sub(1) as i32 * or_width(scale);
    ors + chords
        .iter()
        .map(|chord| keycaps_width(scale, key_labels(chord)))
        .sum::<i32>()
}

fn or_width(scale: Scale) -> i32 {
    let style = Text::new(Role::Caption, Rgb::BLACK);
    measure(scale, OR, style, 0).0 + 2 * scale.px(COLUMN_GAP)
}

fn column_widths(scale: Scale, total: i32, columns: &[KeyColumn]) -> Vec<i32> {
    let style = Text::new(Role::Caption, Rgb::BLACK);
    let wanted: Vec<i32> = columns
        .iter()
        .map(|column| {
            chords_width(scale, column.chords).max(measure(scale, column.caption, style, 0).0)
        })
        .collect();
    let gaps = columns.len().saturating_sub(1) as i32 * scale.px(COLUMN_SPACE);
    if wanted.iter().sum::<i32>() + gaps > total {
        return vec![total / columns.len().max(1) as i32; columns.len()];
    }
    wanted
        .iter()
        .map(|width| width + scale.px(COLUMN_SPACE))
        .collect()
}

pub fn paint_key_columns(
    canvas: &Canvas,
    look: (Scale, &Palette),
    bounds: RECT,
    columns: &[KeyColumn],
) {
    let (scale, palette) = look;
    let caption_top = bounds.top + scale.px(KEYCAP_HEIGHT + COLUMN_GAP);
    let style = Text::new(Role::Caption, palette.text_secondary);
    let mut left = bounds.left;
    for (column, span) in columns
        .iter()
        .zip(column_widths(scale, width(bounds), columns))
    {
        let mut x = left;
        for (index, chord) in column.chords.iter().enumerate() {
            if index > 0 {
                let area = rect(x, bounds.top, or_width(scale), scale.px(KEYCAP_HEIGHT));
                canvas.text(area, OR, style.aligned(Align::Center));
                x += or_width(scale);
            }
            x += keycaps(canvas, look, (x, bounds.top), key_labels(chord));
        }
        let area = rect(left, caption_top, span, scale.px(Role::Caption.line()));
        canvas.text(area, column.caption, style);
        left += span;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyHint {
    pub action: KeyAction,
    pub tab_accepts: TabAccepts,
    pub chords: Vec<String>,
}

impl KeyHint {
    pub fn caption(&self, tried: bool) -> &'static str {
        match (self.action, self.tab_accepts, tried) {
            (KeyAction::Accept, TabAccepts::Phrase, false) => "keeps a phrase",
            (KeyAction::Accept, TabAccepts::Phrase, true) => "\u{2713} kept a phrase",
            (KeyAction::Accept, TabAccepts::All, false) => "keeps the suggestion",
            (KeyAction::Accept, TabAccepts::All, true) => "\u{2713} kept the suggestion",
            (KeyAction::AcceptWord, _, false) => "keeps one word",
            (KeyAction::AcceptWord, _, true) => "\u{2713} kept one word",
            (_, _, false) => "hides it",
            (_, _, true) => "\u{2713} hid it",
        }
    }
}

pub fn key_hints(keymap: &Keymap) -> Vec<KeyHint> {
    [
        (KeyAction::Accept, keymap.accept_all.as_slice()),
        (KeyAction::AcceptWord, keymap.accept_word.as_slice()),
        (KeyAction::Dismiss, &[Chord::ESCAPE][..]),
    ]
    .into_iter()
    .filter(|(_, chords)| !chords.is_empty())
    .map(|(action, chords)| KeyHint {
        action,
        tab_accepts: keymap.tab_accepts,
        chords: chords.iter().map(Chord::label).collect(),
    })
    .collect()
}
