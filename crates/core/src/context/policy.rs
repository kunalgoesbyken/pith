use super::after_caret::{foreign_suggestion, inside_word};
use crate::{Config, FieldSnapshot, LINE_BREAKS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    Disabled,
    Password,
    Composing,
    BlockedApp,
    Selection,
    OtherSuggestion,
    TextAfterCaret,
    InsideWord,
    TooShort,
    NotProse,
    NoRoom,
    NothingGood,
    Elevated,
    AutoPaused,
    Unreadable,
    KeysTaken,
    NoSpot,
    Failed,
}

pub fn check(field: &FieldSnapshot, config: &Config) -> Result<(), SkipReason> {
    evaluate(field, config, false)
}

pub fn enough_context(field: &FieldSnapshot, config: &Config) -> bool {
    field.before.trim().chars().count() >= config.min_context_chars
}

pub fn check_forced(field: &FieldSnapshot, config: &Config) -> Result<(), SkipReason> {
    evaluate(field, config, true)
}

fn evaluate(field: &FieldSnapshot, config: &Config, forced: bool) -> Result<(), SkipReason> {
    if !config.enabled {
        return Err(SkipReason::Disabled);
    }
    if field.is_password {
        return Err(SkipReason::Password);
    }
    if field.composing {
        return Err(SkipReason::Composing);
    }
    if config.is_blocked(&field.app) {
        return Err(SkipReason::BlockedApp);
    }
    if field.tab_moves_on && !config.has_key_outside_navigation() {
        return Err(SkipReason::KeysTaken);
    }
    if field.has_selection {
        return Err(SkipReason::Selection);
    }
    if foreign_suggestion(field) {
        return Err(SkipReason::OtherSuggestion);
    }
    if field.mid_line() {
        if inside_word(&field.before, field.after.text()) {
            return Err(SkipReason::InsideWord);
        }
        if !forced && !field.typed_here {
            return Err(SkipReason::TextAfterCaret);
        }
    }
    let current_line = field.before.rsplit(LINE_BREAKS).next().unwrap_or_default();
    let has_context = !field.before.trim().is_empty();
    if forced {
        return if has_context {
            Ok(())
        } else {
            Err(SkipReason::TooShort)
        };
    }
    if !has_context {
        return Err(SkipReason::TooShort);
    }
    if !is_prose(current_line) {
        return Err(SkipReason::NotProse);
    }
    Ok(())
}

pub(crate) fn is_prose(line: &str) -> bool {
    let visible = line.chars().filter(|c| !c.is_whitespace()).count();
    let letters = line.chars().filter(|c| c.is_alphabetic()).count();
    letters * 2 >= visible
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(before: &str, after: &str) -> FieldSnapshot {
        FieldSnapshot {
            app: "notepad".into(),
            before: before.into(),
            after: after.into(),
            ..Default::default()
        }
    }

    #[test]
    fn matrix() {
        let config = Config {
            apps: &crate::apps::TESTED,
            ..Config::default()
        };
        assert_eq!(check(&field("Hello the", ""), &config), Ok(()));
        assert_eq!(check(&field("Hello the", "\nnext line"), &config), Ok(()));
        assert_eq!(check(&field("Hello the", "\r\nnext line"), &config), Ok(()));
        assert_eq!(check(&field("Hello the", "   "), &config), Ok(()));
        assert_eq!(
            check(&field("Hello the", " world"), &config),
            Err(SkipReason::TextAfterCaret)
        );
        for (before, after, inside) in [
            ("Hello the", " world", false),
            ("Hello ", "world", false),
            ("Hello the", ", and then go", false),
            ("Hello the", "\nnext line", false),
            ("We should shou", "ld meet", true),
            ("We don'", "t meet", true),
            ("Hello the", "x", true),
            ("3", "5", true),
            ("Meet at $", "5", false),
            ("你好", "世界", false),
            ("Hello 你好", " 世界", false),
        ] {
            let mut typed = field(before, after);
            typed.typed_here = true;
            let verdict = check(&typed, &config);
            let expected = if inside {
                Err(SkipReason::InsideWord)
            } else {
                Ok(())
            };
            assert_eq!(verdict, expected, "{before:?} | {after:?}");
            assert_eq!(
                check_forced(&field(before, after), &config),
                expected,
                "forced {before:?} | {after:?}"
            );
        }
        assert_eq!(check(&field("long first line\nhi", ""), &config), Ok(()));
        assert_eq!(check(&field("long first line\r\nhi", ""), &config), Ok(()));
        assert_eq!(check(&field("", ""), &config), Err(SkipReason::TooShort));
        let mut f = field("Hello the", "");
        f.is_password = true;
        assert_eq!(check(&f, &config), Err(SkipReason::Password));
        let mut f = field("Hello the", "");
        f.composing = true;
        assert_eq!(check(&f, &config), Err(SkipReason::Composing));
        let mut f = field("Hello the", "");
        f.has_selection = true;
        assert_eq!(check(&f, &config), Err(SkipReason::Selection));
        let terminal = format!("{}.exe", crate::apps::TERMINAL);
        for app in [
            terminal.as_str(),
            "code",
            "Code.exe",
            "1Password.exe",
            "KEEPASS",
            "Code.EXE",
            "",
            r"C:\Program Files\KeePass\KeePass.exe",
        ] {
            let mut f = field("Hello the", "");
            f.app = app.into();
            assert_eq!(check(&f, &config), Err(SkipReason::BlockedApp), "{app}");
        }
        for line in [
            "123456",
            "4242 4242 4242 4242",
            "+1 (415) 555-0100",
            "$12,345.67",
        ] {
            assert_eq!(
                check(&field(line, ""), &config),
                Err(SkipReason::NotProse),
                "{line}"
            );
        }
        for line in [
            "Hello the",
            "你好世界和平",
            "नमस्ते दोस्त",
            "Meet at 10:30 tomorrow",
            "user@example.com",
        ] {
            assert_eq!(check(&field(line, ""), &config), Ok(()), "{line}");
        }
        for (before, ok) in [
            ("Hi", true),
            ("x", true),
            ("4242 4242", true),
            ("long first line\nhi", true),
            ("long first line\n", true),
            ("", false),
            (" \n\t", false),
        ] {
            let verdict = check_forced(&field(before, ""), &config);
            assert_eq!(verdict.is_ok(), ok, "{before:?}");
        }
        for (change, reason) in [
            (
                (|f: &mut FieldSnapshot| f.is_password = true) as fn(&mut FieldSnapshot),
                SkipReason::Password,
            ),
            (|f| f.composing = true, SkipReason::Composing),
            (|f| f.has_selection = true, SkipReason::Selection),
            (
                |f| f.app = crate::apps::TERMINAL.into(),
                SkipReason::BlockedApp,
            ),
            (|f| f.after = "tail".into(), SkipReason::InsideWord),
            (
                |f| {
                    f.after = " link".into();
                    f.style.color = Some(crate::Rgb::BLACK);
                    f.after_color = Some(crate::Rgb(0xA6_A6A6));
                },
                SkipReason::OtherSuggestion,
            ),
            (
                |f| {
                    f.after = ".".into();
                    f.style.color = Some(crate::Rgb::BLACK);
                    f.after_color = Some(crate::Rgb(0xA6_A6A6));
                },
                SkipReason::OtherSuggestion,
            ),
        ] {
            let mut f = field("Hi", "");
            change(&mut f);
            assert_eq!(check_forced(&f, &config), Err(reason));
        }
        let mut f = field("Hi", " link");
        f.style.color = Some(crate::Rgb::BLACK);
        f.after_color = Some(crate::Rgb(0x00_00EE));
        assert_eq!(check_forced(&f, &config), Ok(()));
        let disabled = Config {
            enabled: false,
            ..Config::default()
        };
        assert_eq!(
            check(&field("Hello the", ""), &disabled),
            Err(SkipReason::Disabled)
        );
        assert_eq!(
            check_forced(&field("Hello the", ""), &disabled),
            Err(SkipReason::Disabled)
        );
    }
}
