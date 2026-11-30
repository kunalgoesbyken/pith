use pith_core::{MemoryKind, Setting, matches_query};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::super::{MeaningView, MemoryLine};
use super::privacy::event_row;
use super::style::clipped;
use super::{notice, switch};
use crate::ui::Tone;

const ROWS_PER_PAGE: usize = 6;

const USE: &str = "Remembers sentences you write and short notes from windows you use, for 30 days. Encrypted to your Windows account. Other programs running as you could still read it. Never sent anywhere.";

const MEANING: &str = "Also finds notes that mean the same with different words. Downloads a 31 MB model once and works on English text. Without it, search uses words only.";

const APPS: &str = "Pith remembers only from these apps. Remove one to forget what it saved from that app and stop saving more.";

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

fn app_counts(lines: &[MemoryLine]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for line in lines {
        match counts.iter_mut().find(|(app, _)| *app == line.app) {
            Some((_, count)) => *count += 1,
            None => counts.push((line.app.clone(), 1)),
        }
    }
    counts
}

fn app_row(app: &str, count: usize) -> Row {
    let items = if count == 1 {
        "1 item"
    } else {
        &format!("{count} items")
    };
    let remove = Item::button(
        "Remove",
        Tone::Standard,
        Action::Apply(Setting::MemorySkip(app.to_string())),
    )
    .named(&format!("Remove {app}"));
    Row::titled(app).caption(items).control(remove)
}

fn skipped_row(app: &str) -> Row {
    let allow = Item::button(
        "Allow",
        Tone::Standard,
        Action::Apply(Setting::MemoryUnskip(app.to_string())),
    )
    .named(&format!("Allow {app}"));
    Row::titled(app).caption("Not remembered").control(allow)
}

fn app_rows(model: &Model) -> Vec<Row> {
    let mut rows: Vec<Row> = app_counts(&model.overview.memory.lines)
        .iter()
        .map(|(app, count)| app_row(app, *count))
        .collect();
    rows.extend(
        model
            .config
            .memory_skip_apps
            .iter()
            .map(|app| skipped_row(app)),
    );
    if rows.is_empty() {
        rows.push(Row::titled("No apps yet").caption(APPS));
    }
    rows
}

fn line_row(line: &MemoryLine) -> Row {
    let title = clipped(&line.text);
    let verb = match line.kind {
        MemoryKind::Wrote => "Wrote in",
        MemoryKind::Saw => "Seen in",
    };
    let place = if line.title.is_empty() {
        line.app.clone()
    } else {
        format!("{}: {}", line.app, line.title)
    };
    let caption = format!("{verb} {}, {}", clipped(&place), line.when);
    let delete = Item::button(
        "Delete",
        Tone::Standard,
        Action::Emit(UiEvent::ForgetMemory(line.text.clone())),
    )
    .named(&format!("Delete {title}"));
    Row::titled(&title).caption(&caption).control(delete)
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

fn remembered_rows(model: &Model) -> Vec<Row> {
    let lines = &model.overview.memory.lines;
    let found: Vec<&MemoryLine> = lines
        .iter()
        .filter(|line| matches_query(&model.memory_query, &[&line.text, &line.app, &line.title]))
        .collect();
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
        .map(line_row)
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
    sheet.heading("Apps");
    sheet.list(app_rows(model));
    sheet.heading("What Pith remembers");
    sheet.list(vec![Row::titled("Search").caption(SEARCH)]);
    sheet.field((Field::Search, "Search memory"), "", 1);
    sheet.list(remembered_rows(model));
    sheet.heading("Forget");
    let count = model.overview.memory.lines.len();
    sheet.list(vec![event_row(
        "Forget everything",
        &format!("Removes all {count} items and the saved file."),
        ("Forget all", Tone::Danger),
        UiEvent::ForgetAllMemory,
    )]);
}
