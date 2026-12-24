use unicode_segmentation::UnicodeSegmentation;

use crate::render::ink::contrast;
use crate::{After, FieldSnapshot, LINE_BREAKS, Rgb, Suffix};

const INK_GAP: f32 = 2.0;
const GREY_SPREAD: u32 = 32;
const NEIGHBOURS: usize = 32;

pub fn has_text_after(after: &str) -> bool {
    !matches!(After::from(after).suffix(), Suffix::Blank)
}

pub fn foreign_suggestion(field: &FieldSnapshot) -> bool {
    let (Some(typed), Some(ahead)) = (field.style.color, field.after_color) else {
        return false;
    };
    let ghostly = match field.after.suffix() {
        Suffix::Blank => false,
        Suffix::Closing(_) => true,
        Suffix::Text => is_grey(ahead),
    };
    ghostly && contrast(typed, ahead) >= INK_GAP
}

fn is_grey(color: Rgb) -> bool {
    let channels = color.channels();
    let low = channels.iter().min().copied().unwrap_or_default();
    let high = channels.iter().max().copied().unwrap_or_default();
    high - low <= GREY_SPREAD
}

pub(crate) fn inside_word(before: &str, after: &str) -> bool {
    let line = before.rsplit(LINE_BREAKS).next().unwrap_or_default();
    let from = line
        .char_indices()
        .rev()
        .nth(NEIGHBOURS - 1)
        .map_or(0, |(index, _)| index);
    let tail = &line[from..];
    let line = after.split(LINE_BREAKS).next().unwrap_or_default();
    let to = line
        .char_indices()
        .nth(NEIGHBOURS)
        .map_or(line.len(), |(index, _)| index);
    let head = &line[..to];
    if tail.is_empty() || head.is_empty() {
        return false;
    }
    let joined = format!("{tail}{head}");
    !joined
        .split_word_bound_indices()
        .any(|(start, _)| start == tail.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgb;

    const INK: Rgb = Rgb(0x20_2124);
    const GREY: Rgb = Rgb(0xA6_A6A6);

    fn ahead(after: &str, before: Option<Rgb>, ahead: Option<Rgb>) -> FieldSnapshot {
        FieldSnapshot {
            before: "Hi Sarah, they look good to".into(),
            after: after.into(),
            style: crate::TextStyle {
                color: before,
                ..Default::default()
            },
            after_color: ahead,
            ..Default::default()
        }
    }

    #[test]
    fn matrix() {
        let rows: [(&str, FieldSnapshot, bool); 16] = [
            (
                "a text ghost in grey",
                ahead(" and send it back by Friday.", Some(INK), Some(GREY)),
                true,
            ),
            (
                "a blue word after black text",
                ahead(" link", Some(Rgb::BLACK), Some(Rgb(0x00_00EE))),
                false,
            ),
            (
                "a blue full stop after black text",
                ahead(".", Some(Rgb::BLACK), Some(Rgb(0x00_00EE))),
                true,
            ),
            (
                "words after the caret in the same ink",
                ahead(" and send it back", Some(INK), Some(INK)),
                false,
            ),
            (
                "dark mode, a text ghost darker than the ink",
                ahead(" and send it", Some(Rgb(0xE8_EAED)), Some(Rgb(0x6B_6B6B))),
                true,
            ),
            (
                "a grey full stop with a space before it",
                ahead(" .", Some(INK), Some(GREY)),
                true,
            ),
            (
                "a lone full stop in grey",
                ahead(".", Some(INK), Some(GREY)),
                true,
            ),
            (
                "dark mode, ghost darker than the ink",
                ahead("?", Some(Rgb(0xE8_EAED)), Some(Rgb(0x6B_6B6B))),
                true,
            ),
            (
                "nothing after the caret",
                ahead("", Some(INK), Some(GREY)),
                false,
            ),
            (
                "same ink after the caret",
                ahead(".", Some(INK), Some(INK)),
                false,
            ),
            (
                "shade noise under the gap",
                ahead(".", Some(INK), Some(Rgb(0x2A_2A2A))),
                false,
            ),
            ("ink before unknown", ahead(".", None, Some(GREY)), false),
            ("colour after unknown", ahead(".", Some(INK), None), false),
            (
                "next line only",
                ahead("\nnext line", Some(INK), Some(GREY)),
                false,
            ),
            ("blanks only", ahead("   ", Some(INK), Some(GREY)), false),
            (
                "closing mark on the next line",
                ahead("\n.", Some(INK), Some(GREY)),
                false,
            ),
        ];
        for (name, field, expected) in rows {
            assert_eq!(foreign_suggestion(&field), expected, "{name}");
        }
    }

    #[test]
    fn has_text_after_matches_the_suffix_rule() {
        for (after, expected) in [
            (".", true),
            (" ?", true),
            (".)", true),
            ("", false),
            ("   ", false),
            (
                "
.", false,
            ),
            (" and more", true),
            (". more", true),
        ] {
            assert_eq!(has_text_after(after), expected, "{after:?}");
        }
    }
}
