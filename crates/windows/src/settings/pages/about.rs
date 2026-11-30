use pith_core::{MAX_LINE_CHARS, MAX_LINES, Setting, SignOff, Tidied};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet};
use super::super::model::Model;
use super::privacy::event_row;
use super::style::clipped;
use super::{notice, switch};
use crate::ui::Tone;

const USE: &str = "Pith uses the facts below when they match what you are writing, and says so under the suggestion (from About you). Off until you turn it on. Encrypted with your Windows account on this PC, never sent anywhere, never in the log.";

const FACTS: &str = "One fact per line: your name, your role and company, people you write to, or a line like I live in Bengaluru. To finish your sign-off, add a line like Sign-off: Thanks, Kunal.";

const PASTE: &str = "Ask ChatGPT or Claude: List every memory you have stored about me. Paste the answer here. You see every line before anything is saved.";

const NOTICED: &str = "If you end three messages with the same closing and name, Pith offers to keep it. Pith only looks at what you type, only while this is on, and saves nothing unless you press Keep.";

const FACT_ROWS: i32 = 6;
const PASTE_ROWS: i32 = 4;

fn problems(tidied: &Tidied) -> Vec<String> {
    let mut parts = Vec::new();
    if tidied.overlong > 0 {
        parts.push(format!(
            "{} longer than {MAX_LINE_CHARS} characters",
            tidied.overlong
        ));
    }
    if tidied.over_limit > 0 {
        parts.push(format!(
            "{} past the limit of {MAX_LINES} lines",
            tidied.over_limit
        ));
    }
    parts
}

pub fn dropped_note(tidied: &Tidied) -> Option<String> {
    let parts = problems(tidied);
    (!parts.is_empty()).then(|| format!("Left out: {}.", parts.join(", ")))
}

pub fn refused_note(tidied: &Tidied) -> Option<String> {
    let parts = problems(tidied);
    (!parts.is_empty()).then(|| format!("Not saved. Shorten or remove: {}.", parts.join(", ")))
}

fn review_caption(review: &Tidied) -> String {
    match dropped_note(review) {
        Some(note) => format!("Skip any line you do not want. {note}"),
        None => "Skip any line you do not want.".to_string(),
    }
}

fn candidate_row(index: usize, line: &str) -> Row {
    let title = clipped(line);
    let skip = Item::button("Skip", Tone::Standard, Action::SkipImport(index))
        .named(&format!("Skip {title}"));
    Row::titled(&title).control(skip)
}

fn add_label(count: usize) -> String {
    if count == 1 {
        "Add 1 line".to_string()
    } else {
        format!("Add {count} lines")
    }
}

fn review_rows(review: &Tidied) -> Vec<Row> {
    let lines = &review.lines;
    let mut rows: Vec<Row> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| candidate_row(index, line))
        .collect();
    let add = Item::button(&add_label(lines.len()), Tone::Primary, Action::AddImport)
        .enabled(!lines.is_empty());
    let cancel = Item::button("Cancel", Tone::Standard, Action::CancelImport);
    rows.push(
        Row::titled("Add these to what Pith knows?")
            .caption(&review_caption(review))
            .buttons(vec![add, cancel]),
    );
    rows
}

fn noticed_row(line: &str) -> Option<Row> {
    let sign_off = SignOff::from_line(line)?;
    let shown = format!("{}, {}", sign_off.closing, sign_off.name);
    let keep = Item::button(
        "Keep",
        Tone::Primary,
        Action::Emit(UiEvent::KeepNoticed(line.to_string())),
    )
    .named(&format!("Keep {shown}"));
    let drop = Item::button(
        "Not now",
        Tone::Standard,
        Action::Emit(UiEvent::DropNoticed(line.to_string())),
    )
    .named(&format!("Not now {shown}"));
    Some(
        Row::titled(&format!("You sign off with \"{shown}\""))
            .caption("Keep it so Pith can finish it for you after the closing.")
            .buttons(vec![keep, drop]),
    )
}

fn noticed_rows(lines: &[String]) -> Vec<Row> {
    let rows: Vec<Row> = lines.iter().filter_map(|line| noticed_row(line)).collect();
    if rows.is_empty() {
        return vec![Row::titled("Nothing yet").caption(NOTICED)];
    }
    rows
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    let about = &model.overview.about;
    sheet.list(vec![
        Row::titled("Use what Pith knows about me")
            .caption(USE)
            .control(switch(
                "Use what Pith knows about me",
                model.config.about_you,
                Setting::AboutYou,
            )),
    ]);
    sheet.heading("What Pith knows");
    sheet.list(vec![Row::titled("Your facts").caption(FACTS)]);
    sheet.field(
        (Field::Facts, "Your facts"),
        &about.lines.join("\n"),
        FACT_ROWS,
    );
    let save = Item::button("Save", Tone::Primary, Action::SaveAbout);
    sheet.list(vec![
        Row::titled("Save changes")
            .caption(&format!(
                "Up to {MAX_LINES} lines of {MAX_LINE_CHARS} characters. Empty and repeated lines are dropped."
            ))
            .control(save),
    ]);
    notice(model, sheet);
    sheet.heading("Bring in what ChatGPT or Claude know");
    sheet.list(vec![Row::titled("Paste their list").caption(PASTE)]);
    sheet.field((Field::Paste, "Pasted memories"), "", PASTE_ROWS);
    match &model.review {
        Some(review) => sheet.list(review_rows(review)),
        None => sheet.list(vec![Row::titled("Review the lines").control(Item::button(
            "Review",
            Tone::Standard,
            Action::ReviewImport,
        ))]),
    }
    sheet.heading("Pith noticed");
    sheet.list(noticed_rows(&about.noticed));
    sheet.heading("Forget");
    sheet.list(vec![event_row(
        "Forget everything",
        "Removes every fact above and the saved file.",
        ("Forget all", Tone::Danger),
        UiEvent::ForgetAbout,
    )]);
}
