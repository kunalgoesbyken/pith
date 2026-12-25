use pith_core::{AppCatalog, MemoryKind, Setting, matches_query};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::super::{ForgetSpan, MeaningView, MemoryLine};
use super::privacy::event_row;
use super::style::clipped;
use super::{notice, switch};
use crate::ui::Tone;

const ROWS_PER_PAGE: usize = 6;

const USE: &str = "Remembers sentences you write and short notes from windows you use, for 30 days. Encrypted to your Windows account. Other programs running as you could still read it. Never sent anywhere.";

const MEANING: &str = "Also finds notes that mean the same with different words. Downloads a 31 MB model once and works on English text. Without it, search uses words only.";

const EXPORT: &str = "Saves every item as a JSON file. The file is plain text, not encrypted, so anyone who opens it can read it.";

const IMPORT: &str = "Adds the items of a JSON file that Export wrote, with their original times. Items that are too old, look private or were forgotten are skipped.";

const SEARCH: &str = "Type words from the text, the app or the window title.";

const EMPTY: &str = "Sentences you write and notes from windows you use appear here.";

fn meaning_rows(model: &Model) -> Vec<Row> {
    let mut rows = vec![
        Row::titled("Search by meaning")
            .caption(MEANING)
            .control(switch(
                "Search by meaning",
                model.config.memory_meaning,
                Setting::MemoryMeaning,
            )),
    ];
    if !model.config.memory_meaning {
        return rows;
    }
    rows.push(match &model.overview.memory.meaning {
        MeaningView::Off => Row::titled("Getting ready"),
        MeaningView::Downloading(transfer) => {
            Row::titled("Downloading the search model").caption(&transfer.describe())
        }
        MeaningView::Loading => Row::titled("Loading the search model"),
        MeaningView::Ready => Row::titled("Meaning search is on"),
        MeaningView::Failed(reason) => Row::titled("The search model is not ready")
            .voiced(reason, Voice::Alert)
            .control(Item::button(
                "Retry",
                Tone::Primary,
                Action::Emit(UiEvent::RetryMeaning),
            )),
    });
    rows
}

fn line_row(apps: &AppCatalog, line: &MemoryLine) -> Row {
    let title = clipped(&line.text);
    let verb = match line.kind {
        MemoryKind::Wrote => "Wrote in",
        MemoryKind::Saw => "Seen in",
    };
    let name = apps.display_name(&line.app);
    let place = if line.title.is_empty() {
        name
    } else {
        format!("{name}: {}", line.title)
    };
    let caption = format!("{verb} {}, {}", clipped(&place), line.when);
    let delete = Item::button(
        "Delete",
        Tone::Standard,
        Action::Emit(UiEvent::ForgetMemory(line.text.clone())),
    )
    .named(&format!("Delete {title}"));
    let window = Item::button(
        "Forget window",
        Tone::Standard,
        Action::Emit(UiEvent::ForgetWindow {
            app: line.app.clone(),
            title: line.title.clone(),
        }),
    )
    .named(&format!("Forget window of {title}"));
    Row::titled(&title)
        .caption(&caption)
        .buttons(vec![delete, window])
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

fn searching(model: &Model) -> bool {
    model.memory_query.split_whitespace().next().is_some()
}

fn found_lines(model: &Model) -> Vec<&MemoryLine> {
    let searching = searching(model);
    model
        .overview
        .memory
        .lines
        .iter()
        .filter(|line| {
            !searching || {
                let name = model.config.apps.display_name(&line.app);
                matches_query(
                    &model.memory_query,
                    &[&line.text, &line.app, &name, &line.title],
                )
            }
        })
        .collect()
}

fn shown_texts(model: &Model) -> Vec<String> {
    found_lines(model)
        .into_iter()
        .map(|line| line.text.clone())
        .collect()
}

fn remembered_rows(model: &Model) -> Vec<Row> {
    let lines = &model.overview.memory.lines;
    let found = found_lines(model);
    if lines.is_empty() {
        return vec![Row::titled("Nothing yet").caption(EMPTY)];
    }
    if found.is_empty() {
        return vec![Row::titled("No match").caption("Nothing remembered fits that search.")];
    }
    let pages = found.len().div_ceil(ROWS_PER_PAGE);
    let page = model.list_page.min(pages - 1);
    let mut rows: Vec<Row> = found
        .into_iter()
        .skip(page * ROWS_PER_PAGE)
        .take(ROWS_PER_PAGE)
        .map(|line| line_row(model.config.apps, line))
        .collect();
    if pages > 1 {
        rows.push(pager_row(page, pages));
    }
    rows
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    let mut switches = vec![
        Row::titled("Remember what I write and work on")
            .caption(USE)
            .control(switch(
                "Remember what I write and work on",
                model.config.long_memory,
                Setting::LongMemory,
            )),
    ];
    if model.config.long_memory {
        switches.extend(meaning_rows(model));
    }
    sheet.list(switches);
    notice(model, sheet);
    super::sources::build(model, sheet);
    sheet.note(
        "Set an app apart, or keep a window out, in Apps.",
        Voice::Quiet,
    );
    sheet.heading("What Pith remembers");
    sheet.list(vec![Row::titled("Search").caption(SEARCH)]);
    sheet.field((Field::Search, "Search memory"), "", 1);
    sheet.list(remembered_rows(model));
    let count = model.overview.memory.lines.len();
    sheet.heading("Export and import");
    sheet.list(vec![
        Row::titled("Export memory").caption(EXPORT).control(
            Item::button("Export\u{2026}", Tone::Standard, Action::ChooseMemoryExport)
                .named("Export memory")
                .enabled(count > 0),
        ),
        Row::titled("Import memory").caption(IMPORT).control(
            Item::button("Import\u{2026}", Tone::Standard, Action::ChooseMemoryImport)
                .named("Import memory"),
        ),
    ]);
    sheet.heading("Forget");
    let mut forget = vec![
        event_row(
            "Forget the last hour",
            "Removes everything saved or shown in the last hour, here and in Recent work.",
            ("Forget hour", Tone::Standard),
            UiEvent::ForgetLast(ForgetSpan::Hour),
        ),
        event_row(
            "Forget today",
            "Removes everything saved or shown since midnight, here and in Recent work.",
            ("Forget today", Tone::Standard),
            UiEvent::ForgetLast(ForgetSpan::Today),
        ),
    ];
    let shown = shown_texts(model);
    if searching(model) && !shown.is_empty() {
        forget.push(event_row(
            "Forget all search results",
            &format!("Removes the {} items that match this search.", shown.len()),
            ("Forget results", Tone::Danger),
            UiEvent::ForgetMemories(shown),
        ));
    }
    forget.push(event_row(
        "Forget everything",
        &format!("Removes all {count} items and the saved file."),
        ("Forget all", Tone::Danger),
        UiEvent::ForgetAllMemory,
    ));
    sheet.list(forget);
}
