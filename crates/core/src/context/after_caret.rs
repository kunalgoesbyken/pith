use crate::render::ink::contrast;
use crate::{After, FieldSnapshot, Suffix};

const INK_GAP: f32 = 2.0;

pub fn only_closers_after(after: &str) -> bool {
    matches!(After::from(after).suffix(), Suffix::Closing(_))
}

pub fn foreign_suggestion(field: &FieldSnapshot) -> bool {
    let (Some(typed), Some(ahead)) = (field.style.color, field.after_color) else {
        return false;
    };
    matches!(field.after.suffix(), Suffix::Closing(_)) && contrast(typed, ahead) >= INK_GAP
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
        let rows: [(&str, FieldSnapshot, bool); 13] = [
            (
                "a text ghost in grey is left to the text after the caret rule",
                ahead(" and send it back by Friday.", Some(INK), Some(GREY)),
                false,
            ),
            (
                "a blue word after black text",
                ahead(" link", Some(Rgb::BLACK), Some(Rgb(0x00_00EE))),
                false,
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
    fn only_closers_after_matches_the_suffix_rule() {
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
            (" and more", false),
            (". more", false),
        ] {
            assert_eq!(only_closers_after(after), expected, "{after:?}");
        }
    }
}
