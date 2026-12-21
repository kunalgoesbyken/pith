use pith_core::{AppCatalog, MemoryKind, Setting, matches_query};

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

const APPS: &str = "Each app gets two choices: whether Pith saves from it, and whether suggestions in it use what was saved.";

const REMEMBER: &str = "Turn off to forget what it saved from this app and stop saving more.";

const NOT_REMEMBERED: &str = "Nothing is saved from this app. Turn on to save from it again.";

const USE_IN_APP: &str = "Turn off to keep saved text out of suggestions in this app. It still saves, and other apps can still use it.";

const EXPORT: &str = "Saves every item as a JSON file. The file is plain text, not encrypted, so anyone who opens it can read it.";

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

fn app_names(model: &Model) -> Vec<String> {
    let config = &model.config;
    let named = model
        .overview
        .memory
        .lines
        .iter()
        .map(|line| &line.app)
        .chain(&config.memory_skip_apps)
        .chain(&config.memory_unused_apps);
    let mut apps: Vec<String> = Vec::new();
    for app in named {
        if !config.apps.is_listed(&apps, app) {
            apps.push(app.clone());
        }
    }
    apps
}

fn saved_in(model: &Model, app: &str) -> usize {
    model
        .overview
        .memory
        .lines
        .iter()
        .filter(|line| model.config.apps.same_app(&line.app, app))
        .count()
}

fn remember_row(model: &Model, app: &str) -> Row {
    let name = model.config.apps.display_name(app);
    let title = format!("Remember from {name}");
    let remembers = model.config.remembers(app);
    let caption = if remembers {
        let saved = saved_in(model, app);
        let items = if saved == 1 {
            "1 item".to_string()
        } else {
            format!("{saved} items")
        };
        format!("{items} saved. {REMEMBER}")
    } else {
        NOT_REMEMBERED.to_string()
    };
    Row::titled(&title)
        .caption(&caption)
        .control(switch(&title, remembers, |on| {
            if on {
                Setting::MemoryUnskip(app.to_string())
            } else {
                Setting::MemorySkip(app.to_string())
            }
        }))
}

fn use_row(model: &Model, app: &str) -> Row {
    let name = model.config.apps.display_name(app);
    let title = format!("Use memory in {name}");
    let uses = model.config.uses_memory_in(app);
    Row::titled(&title)
        .caption(USE_IN_APP)
        .control(switch(&title, uses, |on| {
            if on {
                Setting::MemoryReuse(app.to_string())
            } else {
                Setting::MemoryUnuse(app.to_string())
            }
        }))
}

fn app_rows(model: &Model) -> Vec<Row> {
    let rows: Vec<Row> = app_names(model)
        .iter()
        .flat_map(|app| [remember_row(model, app), use_row(model, app)])
        .collect();
    if rows.is_empty() {
        return vec![Row::titled("No apps yet").caption(APPS)];
    }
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
    let searching = model.memory_query.split_whitespace().next().is_some();
    let found: Vec<&MemoryLine> = lines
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
    sheet.heading("Apps");
    sheet.list(app_rows(model));
    sheet.heading("What Pith remembers");
    sheet.list(vec![Row::titled("Search").caption(SEARCH)]);
    sheet.field((Field::Search, "Search memory"), "", 1);
    sheet.list(remembered_rows(model));
    let count = model.overview.memory.lines.len();
    sheet.heading("Export");
    sheet.list(vec![
        Row::titled("Export memory").caption(EXPORT).control(
            Item::button("Export\u{2026}", Tone::Standard, Action::ChooseMemoryExport)
                .named("Export memory")
                .enabled(count > 0),
        ),
    ]);
    sheet.heading("Forget");
    sheet.list(vec![event_row(
        "Forget everything",
        &format!("Removes all {count} items and the saved file."),
        ("Forget all", Tone::Danger),
        UiEvent::ForgetAllMemory,
    )]);
}
