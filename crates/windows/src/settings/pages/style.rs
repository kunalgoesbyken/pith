use pith_core::{AppCatalog, Setting};
use unicode_segmentation::UnicodeSegmentation;

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::privacy::event_row;
use super::switch;
use crate::settings::{PersonLine, StyleLine};
use crate::ui::Tone;

const ROWS_PER_PAGE: usize = 6;
const TITLE_GRAPHEMES: usize = 56;

const LEARN: &str = "Remembers sentences where you kept a suggestion, so new ones sound like you. Encrypted on this PC, never sent, and only used in the app they came from. Skips password boxes, blocked apps and paused time.";

const PEOPLE: &str = "Experimental. Copies how you wrote to the same person, found from the chat name or a greeting like \"Hi Priya,\". Needs Learn my writing style.";

const NO_PEOPLE: &str = "Appears after you finish a few sentences to the same person.";

const CARRY: &str = "Sentences carry over between chats in the same app. Turning this off stops learning and using them. They stay here until you remove them.";

pub(super) fn clipped(text: &str) -> String {
    let head: String = text.graphemes(true).take(TITLE_GRAPHEMES).collect();
    if head.len() == text.len() {
        head
    } else {
        format!("{head}\u{2026}")
    }
}

fn sentence_row(apps: &AppCatalog, line: &StyleLine) -> Row {
    let title = clipped(&line.text);
    let app = apps.display_name(&line.app);
    let forget = Item::button(
        "Forget",
        Tone::Standard,
        Action::Emit(UiEvent::ForgetSentence {
            app: line.app.clone(),
            text: line.text.clone(),
        }),
    )
    .named(&format!("Forget {title} in {app}"));
    Row::titled(&title).caption(&app).control(forget)
}

fn person_row(person: &PersonLine) -> Row {
    let count = match person.count {
        1 => "1 sentence".to_string(),
        many => format!("{many} sentences"),
    };
    let forget = Item::button(
        "Forget",
        Tone::Standard,
        Action::Emit(UiEvent::ForgetPerson {
            key: person.key.clone(),
        }),
    )
    .named(&format!("Forget {}", person.name));
    Row::titled(&clipped(&person.name))
        .caption(&count)
        .control(forget)
}

fn people_rows(model: &Model) -> Vec<Row> {
    let people = &model.overview.people;
    if people.is_empty() {
        return vec![Row::titled("No one yet").caption(NO_PEOPLE)];
    }
    people.iter().map(person_row).collect()
}

fn pager_row(page: usize, pages: usize) -> Row {
    let turn = |label: &str, target: usize, enabled: bool| {
        Item::button(label, Tone::Standard, Action::ListPage(target)).enabled(enabled)
    };
    Row::titled(&format!("Page {} of {pages}", page + 1)).buttons(vec![
        turn("Previous", page.saturating_sub(1), page > 0),
        turn("Next", page + 1, page + 1 < pages),
    ])
}

fn learned_rows(model: &Model) -> Vec<Row> {
    let lines = &model.overview.style;
    if lines.is_empty() {
        return vec![Row::titled("Nothing learned yet").caption(
            "Sentences appear here after you keep a suggestion and finish the sentence.",
        )];
    }
    let pages = lines.len().div_ceil(ROWS_PER_PAGE);
    let page = model.list_page.min(pages - 1);
    let mut rows: Vec<Row> = lines
        .iter()
        .skip(page * ROWS_PER_PAGE)
        .take(ROWS_PER_PAGE)
        .map(|line| sentence_row(model.config.apps, line))
        .collect();
    if pages > 1 {
        rows.push(pager_row(page, pages));
    }
    rows.push(event_row(
        "Forget everything",
        &format!("Removes all {} remembered sentences.", lines.len()),
        ("Forget all", Tone::Danger),
        UiEvent::ForgetStyle,
    ));
    rows
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    sheet.heading("Your style");
    sheet.list(vec![
        Row::titled("Learn my writing style")
            .caption(LEARN)
            .control(switch(
                "Learn my writing style",
                model.config.style_memory,
                Setting::StyleMemory,
            )),
        Row::titled("Match the person I write to")
            .caption(PEOPLE)
            .control(switch(
                "Match the person I write to",
                model.config.people_memory,
                Setting::PeopleMemory,
            )),
    ]);
    sheet.heading("People");
    sheet.list(people_rows(model));
    sheet.heading("What Pith learned");
    sheet.list(learned_rows(model));
    sheet.note(CARRY, Voice::Quiet);
}
