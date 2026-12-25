use pith_core::{
    AUTO_PAUSE_MINUTES, Access, AppCatalog, AppsMode, CONFIG_FILE, Counts, ForegroundApp,
    HISTORY_DAYS, Pause, PauseSpan, RESUME_LABEL, Setting, TrayCommand, WaitingItem, duration,
};

use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::super::page::Page;
use super::super::{ConfigProblem, StatsView, UiEvent};
use super::style::clipped;
use super::{backend_name, switch, why};
use crate::apps::APPS;
use crate::host::rival::Rival;
use crate::ui::number;
use crate::ui::{Tone, key_hints};

const WAITING_SHOWN: usize = 10;

const WAITING: &str = "Things you said you would do, from sentences you typed that Memory keeps, like \"I'll send the deck by Friday\". English only. Pith never sends, books or clicks anything.";

const WAITING_EMPTY: &str = "Nothing right now. A promise shows the day before it is due.";

const WAITING_NO_MEMORY: &str = "Nothing to show while Memory is off. Turn on Remember what I write and work on in Settings, Memory.";

fn command(command: TrayCommand) -> Action {
    Action::Emit(UiEvent::Command(command))
}

fn headline(model: &Model) -> &'static str {
    let held = model
        .overview
        .config_problem
        .as_ref()
        .is_some_and(|problem| problem.paused);
    match (model.config.enabled, &model.overview.pause) {
        (false, _) => "Pith is off",
        (true, Some(_)) => "Pith is paused",
        (true, None) if held => "Pith is paused",
        (true, None) => "Pith is on",
    }
}

fn problem_row(problem: &ConfigProblem) -> Row {
    let buttons = vec![
        Item::button(
            "Open file",
            Tone::Standard,
            Action::Emit(UiEvent::OpenConfigFile),
        ),
        Item::button("Reset", Tone::Primary, Action::Emit(UiEvent::RepairConfig))
            .named("Reset the settings file"),
    ];
    Row::titled("Settings file")
        .caption(&format!(
            "{} Reset drops the lines Pith could not use and keeps your old file next to it as {CONFIG_FILE}.bad.",
            problem.text
        ))
        .buttons(buttons)
}

fn detail(model: &Model) -> String {
    format!(
        "{}. {}",
        model.overview.status.trim_end_matches('.'),
        backend_name(&model.config.backend(model.recommended))
    )
}

fn pause_row(model: &Model) -> Row {
    match &model.overview.pause {
        None => {
            let buttons = PauseSpan::CHOICES
                .into_iter()
                .filter(|span| *span != PauseSpan::UntilResumed)
                .map(|span| {
                    Item::button(
                        &span.short_label(),
                        Tone::Standard,
                        command(TrayCommand::Pause(span)),
                    )
                    .named(&span.label())
                })
                .collect();
            Row::titled("Pause")
                .caption("Stop suggesting for a while.")
                .buttons(buttons)
        }
        Some(Pause::BatterySaver) => Row::titled("Paused by battery saver")
            .caption("Pith starts again when battery saver turns off."),
        Some(pause) => Row::titled("Paused")
            .caption(match pause {
                Pause::UntilResumed => {
                    "Suggestions stay off, even after you restart Pith, until you resume."
                }
                _ => "Suggestions start again when the pause ends.",
            })
            .control(Item::button(
                RESUME_LABEL,
                Tone::Primary,
                command(TrayCommand::Resume),
            )),
    }
}

fn auto_paused_rows(model: &Model) -> Vec<Row> {
    model
        .overview
        .auto_paused
        .iter()
        .map(|app| {
            let name = APPS.display_name(app);
            Row::titled(&format!("Paused in {name}"))
                .caption(&format!(
                    "You ignored suggestions there several times in a row. Pith starts again by itself in {}.",
                    PauseSpan::Minutes(AUTO_PAUSE_MINUTES).short_label()
                ))
                .control(
                    Item::button(
                        RESUME_LABEL,
                        Tone::Primary,
                        command(TrayCommand::ResumeApp(app.clone())),
                    )
                    .named(&format!("Resume in {name}")),
                )
        })
        .collect()
}

fn app_caption(app: &ForegroundApp, mode: AppsMode) -> &'static str {
    match (app.access, app.switch.is_some()) {
        (Access::On, _) => "Pith suggests here.",
        (Access::OptedIn, _) => "You turned Pith on in this editor.",
        (Access::OffByDefault, _) if mode == AppsMode::Only => {
            "Pith is only on in the apps you picked."
        }
        (Access::OffByDefault, _) => "Code editors start turned off.",
        (Access::Off, true) => "You turned Pith off here.",
        (Access::Off, false) => "Pith never runs here.",
    }
}

fn app_row(model: &Model) -> Row {
    let Some(app) = &model.overview.app else {
        let toggle = Item::toggle("Suggest in the app you were using", false, Action::None);
        return Row::titled("Suggest in the app you were using")
            .caption("Switch to an app, then come back.")
            .control(toggle.enabled(false));
    };
    let title = format!("Suggest in {}", app.name);
    let on = matches!(app.access, Access::On | Access::OptedIn);
    let toggle =
        Item::toggle(&title, on, command(TrayCommand::ChangeApp)).enabled(app.switch.is_some());
    Row::titled(&title)
        .caption(app_caption(app, model.config.apps_mode))
        .control(toggle)
}

fn rival_row(rival: &Rival) -> Row {
    match rival {
        Rival::TextSuggestions => Row::titled("Windows text suggestions are on")
            .caption("They can show a second suggestion in the same fields.")
            .control(Item::button(
                "Review",
                Tone::Standard,
                Action::Emit(UiEvent::OpenTypingSettings),
            )),
        Rival::App(name) => Row::titled(&format!("{name} is also suggesting text"))
            .caption("Two tools suggesting in one field can clash."),
    }
}

fn key_columns(model: &Model) -> Vec<(Vec<String>, String)> {
    key_hints(&model.config.keymap())
        .into_iter()
        .map(|hint| {
            let caption = hint.caption(false).to_string();
            (hint.chords, caption)
        })
        .collect()
}

fn tiles(model: &Model, counts: &Counts) -> Vec<Item> {
    let rate = counts.kept_percent().map_or_else(
        || "\u{2013}".to_string(),
        |percent| format!("{}%", number(percent)),
    );
    let saved = duration(counts.seconds_saved(model.config.typing_wpm), number);
    [
        (number(counts.words), "Words added today"),
        (rate, "Suggestions kept"),
        (saved, "Time saved today"),
    ]
    .into_iter()
    .map(|(value, caption)| Item::tile(&format!("{caption}: {value}"), &value, caption))
    .collect()
}

fn waiting_row(apps: &AppCatalog, item: &WaitingItem) -> Row {
    let title = clipped(&item.what);
    let caption = format!("{}, {}", clipped(&apps.display_name(&item.who)), item.when);
    let clear = |label: &str| {
        Item::button(
            label,
            Tone::Standard,
            Action::Emit(UiEvent::ClearWaiting(item.key.clone())),
        )
        .named(&format!("{label}: {title}"))
    };
    Row::titled(&title)
        .caption(&caption)
        .buttons(vec![clear("Done"), clear("Not this")])
}

fn waiting(model: &Model, sheet: &mut Sheet) {
    sheet.heading("Waiting for you");
    let mut rows = vec![
        Row::titled("Show what is waiting for you")
            .caption(WAITING)
            .control(switch(
                "Show what is waiting for you",
                model.config.waiting,
                Setting::Waiting,
            )),
    ];
    if model.config.waiting {
        let items = &model.overview.waiting;
        if items.is_empty() {
            let empty = if model.config.long_memory {
                WAITING_EMPTY
            } else {
                WAITING_NO_MEMORY
            };
            rows.push(Row::titled("Nothing waiting").caption(empty));
        }
        rows.extend(
            items
                .iter()
                .take(WAITING_SHOWN)
                .map(|item| waiting_row(model.config.apps, item)),
        );
        if items.len() > WAITING_SHOWN {
            rows.push(Row::titled(&format!(
                "{} more not shown",
                items.len() - WAITING_SHOWN
            )));
        }
    }
    sheet.list(rows);
}

fn activity(model: &Model, sheet: &mut Sheet) {
    let StatsView { today, total, days } = &model.overview.stats;
    sheet.heading("Today");
    if today.shown == 0 && total.shown == 0 {
        sheet.lead_text(
            "Nothing yet. Click in any text box, type a sentence and pause for a second.",
        );
        return;
    }
    sheet.stats(tiles(model, today));
    let span = number(HISTORY_DAYS as u64);
    sheet.heading(&format!("Last {span} days"));
    let caption = format!("Words added per day, {} in total", number(total.words));
    sheet.strip(Item::strip(
        &format!("Words added per day over the last {span} days"),
        &caption,
        *days,
    ));
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    let switch = switch("Turn Pith on", model.config.enabled, Setting::Enabled);
    sheet.banner(headline(model), &detail(model), switch);
    if let Some(problem) = &model.overview.config_problem {
        sheet.list(vec![problem_row(problem)]);
    }
    let mut rows = vec![pause_row(model), app_row(model)];
    rows.extend(why::row(model));
    rows.extend(auto_paused_rows(model));
    sheet.list(rows);
    if let Some(rival) = &model.rival {
        sheet.heading("Heads up");
        sheet.list(vec![rival_row(rival)]);
    }
    waiting(model, sheet);
    activity(model, sheet);
    let change =
        Item::button("Change", Tone::Quiet, Action::Go(Page::Shortcuts)).named("Change shortcuts");
    sheet.heading_action("Shortcuts", change);
    sheet.keys(key_columns(model));
    sheet.note(&model.config.reach().footer(), Voice::Quiet);
}
