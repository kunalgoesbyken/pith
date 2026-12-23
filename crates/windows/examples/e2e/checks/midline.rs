use std::time::Duration;

use pith_core::{Action, Placement, SkipReason, Suffix, check};
use pith_windows::KeyAction;
use windows::Win32::Foundation::{HWND, RECT};

use crate::common::{overlay_visible, window_rect};
use crate::harness::actions::{
    inserted, is_hide, is_request, is_show, last_show, requests, visible_text,
};
use crate::harness::edit::{get_text, select, select_range, send_text, set_text};
use crate::harness::fixtures::PROSE;
use crate::harness::fixtures::rig_config;
use crate::harness::rig::Rig;
use crate::harness::screen::{caret_screen, monitor_of, monitor_rect, move_host, pill_body};
use crate::harness::text::{tail, utf16_len, word_count};

const MIN_GLYPH_PX: i32 = 4;

const FIT_SUFFIX: &str = ".";

const FIT_EDGE_PX: i32 = 42;

const CROWDED_EDGE_PX: i32 = 24;

const FIT_MIN_WORDS: usize = 5;

const MIDLINE_SUFFIXES: [&str; 3] = [".", "?", "."];

const CLOSING_SUFFIXES: [&str; 8] = [")", "」", "）。", "”", ". ", "?!", "؟", "\""];

const TYPED_WORD: &str = " really";

const TEXT_AFTERS: [&str; 3] = [
    " so we can move on.",
    " tomorrow morning",
    " and I will follow up.",
];

const TEXT_SUFFIXES: [&str; 9] = [
    " world",
    ", and then",
    "x",
    "(",
    "$5",
    "😀",
    " @alice",
    "%",
    " #release",
];

pub(crate) fn text_after_caret(rig: &mut Rig) {
    let field = rig.a;
    rig.fresh_at(field, "We should schedule the review for next week", 10);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "no suggestion when the caret is put in front of text and nothing is typed",
        !seen.iter().any(is_show) && !seen.iter().any(is_request),
        format!("{seen:?}"),
    );
    rig.key(KeyAction::Trigger);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "the Suggest now key asks even when nothing was typed in front of the text",
        seen.iter().any(is_request),
        format!("{} requests", requests(&seen).len()),
    );
    rig.fresh_at(field, "We should schedule the review for next week", 10);
    rig.type_slowly(field.edit, "really ", 20);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "typing in front of a word asks for a suggestion",
        seen.iter().any(is_request),
        format!("{} requests", requests(&seen).len()),
    );
    rig.fresh_at(field, "We should schedule the review for next week", 14);
    rig.type_slowly(field.edit, "x", 20);
    rig.key(KeyAction::Trigger);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "typing inside a word asks for nothing, the Suggest now key included",
        !seen.iter().any(is_show) && !seen.iter().any(is_request),
        format!("{seen:?}"),
    );
    rig.place(field, "We should schedule the review for next week   ", 43);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "caret before trailing spaces still suggests",
        seen.iter().any(is_request),
        format!("{} requests", requests(&seen).len()),
    );
    rig.place(
        field,
        "We should schedule the review for\rnext week is fine",
        33,
    );
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "caret at the end of a line with text on the next line still suggests",
        requests(&seen)
            .first()
            .is_some_and(|r| r.prompt.ends_with("review") && r.forced_prefix == " for"),
        format!(
            "{:?}",
            requests(&seen)
                .iter()
                .map(|r| r.prompt.clone())
                .collect::<Vec<_>>()
        ),
    );
}

fn last_placement(seen: &[Action]) -> Option<Placement> {
    seen.iter().rev().find_map(|action| match action {
        Action::Show { placement, .. } => Some(*placement),
        _ => None,
    })
}

fn midline_reader(rig: &mut Rig) {
    let field = rig.a;
    let prefix = PROSE[0];
    let config = rig_config();
    for suffix in ["", "   "].into_iter().chain(CLOSING_SUFFIXES) {
        rig.fresh_at(field, &format!("{prefix}{suffix}"), utf16_len(prefix));
        let snapshot = rig.read(field);
        let found = snapshot.as_ref().map(|s| s.after.suffix().clone());
        let expected = if suffix.trim().is_empty() {
            Suffix::Blank
        } else {
            Suffix::Closing(suffix.trim().to_string())
        };
        rig.check(
            &format!("reader classifies {suffix:?} after the caret"),
            found.as_ref() == Some(&expected)
                && snapshot.as_ref().is_some_and(|s| check(s, &config).is_ok()),
            format!("{found:?}"),
        );
    }
    for suffix in TEXT_SUFFIXES {
        rig.fresh_at(field, &format!("{prefix}{suffix}"), utf16_len(prefix));
        let snapshot = rig.read(field);
        let inside = suffix.starts_with(char::is_alphanumeric);
        let placed = snapshot.as_ref().map(|s| check(s, &config));
        let typed = snapshot.map(|mut s| {
            s.typed_here = true;
            check(&s, &config)
        });
        let (placed_expected, typed_expected) = if inside {
            (Err(SkipReason::InsideWord), Err(SkipReason::InsideWord))
        } else {
            (Err(SkipReason::TextAfterCaret), Ok(()))
        };
        rig.check(
            &format!("reader reads {suffix:?} after the caret and the verdict follows typing"),
            placed == Some(placed_expected) && typed == Some(typed_expected),
            format!("placed {placed:?}, typed {typed:?}"),
        );
    }
}

fn midline_cases() -> Vec<(&'static str, &'static str)> {
    PROSE
        .into_iter()
        .zip(MIDLINE_SUFFIXES.into_iter().cycle())
        .collect()
}

fn midline_suggestion<'a>(
    rig: &mut Rig,
    cases: &[(&'a str, &'a str)],
    min_words: usize,
) -> Option<(&'a str, &'a str, Vec<Action>)> {
    let field = rig.a;
    for &(prefix, suffix) in cases {
        rig.fresh(field, "");
        rig.place(field, &format!("{prefix}{suffix}"), utf16_len(prefix));
        if let Some((first, _)) = rig.wait_for(Duration::from_secs(5), is_show) {
            let mut seen = vec![first];
            seen.extend(rig.settle(Duration::from_millis(500)));
            if last_show(&seen).is_some_and(|text| word_count(&text) >= min_words) {
                return Some((prefix, suffix, seen));
            }
        }
    }
    None
}

pub(crate) fn midline_fit(rig: &mut Rig) {
    let field = rig.a;
    let monitor = monitor_rect(monitor_of(HWND(field.host as _)));
    let rect = window_rect(HWND(field.host as _));
    let cases: Vec<(&str, &str)> = PROSE
        .into_iter()
        .map(|prefix| (prefix, FIT_SUFFIX))
        .collect();
    let Some((prefix, suffix, seen)) = midline_suggestion(rig, &cases, FIT_MIN_WORDS) else {
        return rig.check("fit setup", false, "no suggestion".into());
    };
    let full = last_show(&seen).unwrap_or_default();
    rig.key(KeyAction::AcceptWord);
    let seen = rig.settle(Duration::from_millis(500));
    let word = inserted(&seen).concat();
    let remainder = visible_text(&seen).unwrap_or_default();
    rig.check(
        "a word accept leaves the rest of the suggestion in the pill",
        !word.is_empty() && full == format!("{word}{remainder}"),
        format!("full {full:?}, word {word:?}, rest {remainder:?}"),
    );
    let (caret_x, _) = caret_screen(field.edit, utf16_len(prefix) + utf16_len(&word));
    move_host(
        field,
        rect.left + monitor.right - FIT_EDGE_PX - caret_x,
        rect.top,
    );
    let drawn = visible_text(&rig.settle(Duration::from_millis(700)));
    let pill = pill_body();
    rig.check(
        "the cut pill stays on screen inside the room next to the caret",
        pill.is_some_and(|p| p.right <= monitor.right && p.left >= caret_x - 12),
        format!(
            "caret {caret_x}, pill {:?}, monitor right {}",
            pill.map(|p| (p.left, p.right)),
            monitor.right
        ),
    );
    let shown = drawn.clone().unwrap_or_default();
    let rest = remainder.strip_prefix(shown.as_str()).unwrap_or_default();
    let whole_words = shown
        .chars()
        .next_back()
        .zip(rest.chars().next())
        .is_none_or(|(last, next)| !(last.is_alphanumeric() && next.is_alphanumeric()));
    rig.check(
        "a remainder that does not fit is drawn cut to whole words",
        !shown.is_empty() && !rest.is_empty() && whole_words,
        format!("rest {remainder:?}, drawn {drawn:?}"),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(700));
    let landed = inserted(&seen).concat();
    println!("[INFO] pill fit {landed:?} of {remainder:?}");
    rig.check(
        "accepting inserts exactly the text that was drawn",
        landed == shown && get_text(field.edit) == format!("{prefix}{word}{landed}{suffix}"),
        format!(
            "drawn {drawn:?}, inserts {:?}, tail {:?}",
            inserted(&seen),
            tail(&get_text(field.edit))
        ),
    );
    move_host(field, rect.left, rect.top);
    std::thread::sleep(Duration::from_millis(300));
    rig.drain();
    send_text(field.edit, "z");
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "suggesting goes on after an accept from a cut pill",
        seen.iter().any(is_request),
        format!("{} requests", requests(&seen).len()),
    );
}

fn typed_midline_suggestion<'a>(
    rig: &mut Rig,
    cases: &[(&'a str, &'a str)],
) -> Option<(&'a str, &'a str, Vec<Action>)> {
    let field = rig.a;
    for &(prefix, after) in cases {
        rig.fresh_at(field, &format!("{prefix}{after}"), utf16_len(prefix));
        rig.type_slowly(field.edit, TYPED_WORD, 15);
        if let Some((first, _)) = rig.wait_for(Duration::from_secs(5), is_show) {
            let mut seen = vec![first];
            seen.extend(rig.settle(Duration::from_millis(500)));
            if last_show(&seen).is_some() {
                return Some((prefix, after, seen));
            }
        }
    }
    None
}

pub(crate) fn midline_typed(rig: &mut Rig) {
    let field = rig.a;
    let cases: Vec<(&str, &str)> = PROSE
        .into_iter()
        .zip(TEXT_AFTERS.into_iter().cycle())
        .collect();
    let Some((prefix, after, seen)) = typed_midline_suggestion(rig, &cases) else {
        return rig.check("typed mid-line setup", false, "no suggestion".into());
    };
    let suggestion = last_show(&seen).unwrap_or_default();
    let first_after = after.split_whitespace().next().unwrap_or_default();
    rig.check(
        "typing in front of text shows a suggestion in the pill that does not repeat that text",
        matches!(last_placement(&seen), Some(Placement::BelowCaret(_)))
            && !suggestion.trim_end().ends_with(first_after),
        format!(
            "{suggestion:?} before {after:?}, {:?}",
            last_placement(&seen)
        ),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1500));
    let landed = inserted(&seen).concat();
    let text = get_text(field.edit);
    rig.check(
        "accepting inserts at the caret, keeps the text after it and leaves one space at each join",
        !landed.is_empty()
            && text == format!("{prefix}{TYPED_WORD}{landed}{after}")
            && !text.contains("  "),
        format!("inserts {:?}, text {:?}", inserted(&seen), tail(&text)),
    );
    rig.check(
        "a full accept in front of text asks for nothing until you type again",
        visible_text(&seen).is_some() || requests(&seen).is_empty(),
        format!("{} requests", requests(&seen).len()),
    );
    let Some((prefix, after, _)) = typed_midline_suggestion(rig, &cases) else {
        return rig.check("typed mid-line move setup", false, "no suggestion".into());
    };
    select(field.edit, 0);
    let seen = rig.settle(Duration::from_millis(1000));
    rig.check(
        "moving the caret into the text hides the suggestion and asks for nothing",
        seen.iter().any(is_hide)
            && !seen.iter().any(is_show)
            && !seen.iter().any(is_request)
            && !overlay_visible(),
        format!("{seen:?}"),
    );
    let end = utf16_len(prefix) + utf16_len(TYPED_WORD);
    rig.fresh_at(field, &format!("{prefix}{TYPED_WORD}{after}"), end);
    select_range(field.edit, end - 1, end);
    send_text(field.edit, "");
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "deleting a letter in front of text asks for nothing",
        !seen.iter().any(is_show) && !seen.iter().any(is_request),
        format!("{seen:?}"),
    );
}

pub(crate) fn midline_crowded(rig: &mut Rig) {
    let field = rig.a;
    let monitor = monitor_rect(monitor_of(HWND(field.host as _)));
    let rect = window_rect(HWND(field.host as _));
    let Some((prefix, _, _)) = midline_suggestion(rig, &midline_cases(), 1) else {
        return rig.check("crowded setup", false, "no suggestion".into());
    };
    let (caret_x, _) = caret_screen(field.edit, utf16_len(prefix));
    move_host(
        field,
        rect.left + monitor.right - CROWDED_EDGE_PX - caret_x,
        rect.top,
    );
    let seen = rig.settle(Duration::from_millis(700));
    rig.check(
        "a pill with no room for one word hides the suggestion",
        visible_text(&seen).is_none() && !overlay_visible(),
        format!("{:?}", visible_text(&seen)),
    );
    let base = get_text(field.edit);
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(500));
    rig.check(
        "accept inserts nothing when nothing was drawn",
        inserted(&seen).is_empty() && get_text(field.edit) == base,
        format!("{:?}", inserted(&seen)),
    );
    move_host(field, rect.left, rect.top);
    let seen = rig.settle(Duration::from_millis(1500));
    rig.check(
        "moving the window gives the suggestion another try",
        seen.iter().any(is_request),
        format!("{} requests", requests(&seen).len()),
    );
}

pub(crate) fn midline(rig: &mut Rig) {
    midline_reader(rig);
    let field = rig.a;
    let Some((prefix, suffix, seen)) = midline_suggestion(rig, &midline_cases(), 1) else {
        return rig.check("mid-line setup", false, "no suggestion".into());
    };
    let suggestion = last_show(&seen).unwrap_or_default();
    rig.check(
        "a suggestion before closing punctuation shows in the pill and does not repeat it",
        matches!(last_placement(&seen), Some(Placement::BelowCaret(_)))
            && !suggestion.trim_start().starts_with(|c| suffix.contains(c))
            && !suggestion.ends_with(|c| suffix.contains(c)),
        format!(
            "{suggestion:?} before {suffix:?}, {:?}",
            last_placement(&seen)
        ),
    );
    std::thread::sleep(Duration::from_millis(200));
    let (caret_x, caret_y) = caret_screen(field.edit, utf16_len(prefix));
    let pill = pill_body();
    rig.check(
        "the pill starts at the caret, stays off the text after it and is wide enough for the suggestion",
        pill.is_some_and(|p| {
            !((p.left..p.right).contains(&(caret_x + 2))
                && (p.top..p.bottom).contains(&(caret_y + 4)))
                && (p.left - caret_x).abs() <= 12
                && p.right - p.left >= suggestion.chars().count() as i32 * MIN_GLYPH_PX
        }),
        format!(
            "caret ({caret_x},{caret_y}), pill {:?}",
            pill.map(|p| (p.left, p.top, p.right, p.bottom))
        ),
    );
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(700));
    let landed = inserted(&seen).concat();
    rig.check(
        "accepting inserts at the caret and keeps the text after it",
        !landed.is_empty() && get_text(field.edit) == format!("{prefix}{landed}{suffix}"),
        format!(
            "inserts {:?}, tail {:?}",
            inserted(&seen),
            tail(&get_text(field.edit))
        ),
    );
    let Some((prefix, suffix, _)) = midline_suggestion(rig, &midline_cases(), 1) else {
        return rig.check("mid-line stale setup", false, "no suggestion".into());
    };
    let changed = format!("{prefix}!");
    set_text(field.edit, &changed);
    select(field.edit, utf16_len(prefix));
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(700));
    rig.check(
        "tab after the text beyond the caret changed never pastes the stale suggestion",
        inserted(&seen).is_empty() && get_text(field.edit) == changed,
        format!("was {suffix:?}, inserts {:?}", inserted(&seen)),
    );
}

const NEXT_LINE: &str = "Thanks, Sam";

fn rows_overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

pub(crate) fn ghost_keeps_off_the_next_line(rig: &mut Rig) {
    let field = rig.a;
    for prefix in PROSE {
        rig.fresh(field, "");
        rig.place(field, &format!("{prefix}\r{NEXT_LINE}"), utf16_len(prefix));
        let Some((first, _)) = rig.wait_for(Duration::from_secs(5), is_show) else {
            continue;
        };
        let mut seen = vec![first];
        seen.extend(rig.settle(Duration::from_millis(600)));
        let start = utf16_len(prefix) + 1;
        let (left, top) = caret_screen(field.edit, start);
        let (right, _) = caret_screen(field.edit, start + utf16_len(NEXT_LINE));
        let (_, caret_y) = caret_screen(field.edit, utf16_len(prefix));
        let line_height = top - caret_y;
        let next_line = RECT {
            left,
            top,
            right,
            bottom: top + line_height,
        };
        let drawn = pill_body();
        rig.check(
            "ghost: a suggestion at the end of a line does not draw over the text of the next line",
            !matches!(last_placement(&seen), Some(Placement::Inline(_)))
                && drawn.is_some_and(|rect| !rows_overlap(rect, next_line)),
            format!(
                "placement {:?}, drawn {:?}, next line {:?}",
                last_placement(&seen),
                drawn.map(|r| (r.left, r.top, r.right, r.bottom)),
                (
                    next_line.left,
                    next_line.top,
                    next_line.right,
                    next_line.bottom
                )
            ),
        );
        rig.fresh(field, "");
        rig.place(field, prefix, utf16_len(prefix));
        let again = rig
            .wait_for(Duration::from_secs(20), is_show)
            .map(|(action, _)| vec![action]);
        let placement = again.as_deref().and_then(last_placement);
        rig.check(
            "ghost: with nothing after the caret the suggestion is still drawn inline",
            matches!(placement, Some(Placement::Inline(_))),
            format!("{placement:?}"),
        );
        return;
    }
    rig.check("ghost next line setup", false, "no suggestion".into());
}
