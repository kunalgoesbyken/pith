use pith_core::{AppCatalog, AppsMode, Setting};

use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::switch;
use crate::ui::Tone;

const ALLOWED_CAPTION: &str = "You turned Pith on in this editor.";
const PICKED_CAPTION: &str = "Pith is on here.";

fn rule_row(name: &str, verb: &str, caption: &str, setting: Setting) -> Row {
    let button = Item::button(
        &format!("Turn {verb}"),
        Tone::Standard,
        Action::Apply(setting),
    )
    .named(&format!("Turn Pith {verb} in {name}"));
    Row::titled(name).caption(caption).control(button)
}

fn blocked_row(apps: &AppCatalog, name: &str) -> Row {
    let setting = Setting::Unblock(name.to_string());
    rule_row(&apps.display_name(name), "on", "Pith is off here.", setting)
}

fn allowed_row(apps: &AppCatalog, name: &str, caption: &str) -> Row {
    let setting = Setting::Disallow(name.to_string());
    rule_row(&apps.display_name(name), "off", caption, setting)
}

fn mode_rows(model: &Model) -> Vec<Row> {
    vec![
        Row::titled("Only in the apps I pick")
            .caption("Pith stays off everywhere else, including apps you install later.")
            .control(switch(
                "Only in the apps I pick",
                model.config.apps_mode == AppsMode::Only,
                |on| {
                    Setting::AppsMode(if on {
                        AppsMode::Only
                    } else {
                        AppsMode::AllExcept
                    })
                },
            )),
    ]
}

fn rule_rows(model: &Model) -> Vec<Row> {
    let config = &model.config;
    let rows: Vec<Row> = config
        .apps
        .distinct(&config.blocked_apps)
        .iter()
        .map(|name| blocked_row(config.apps, name))
        .chain(
            config
                .apps
                .distinct(&config.allowed_apps)
                .iter()
                .map(|name| allowed_row(config.apps, name, ALLOWED_CAPTION)),
        )
        .chain(
            config
                .apps
                .distinct(&config.only_apps)
                .iter()
                .filter(|_| config.apps_mode == AppsMode::Only)
                .map(|name| allowed_row(config.apps, name, PICKED_CAPTION)),
        )
        .collect();
    if !rows.is_empty() {
        return rows;
    }
    let caption = if config.apps_mode == AppsMode::Only {
        "Pith stays off everywhere until you add an app."
    } else {
        "Turn Pith off or on in an app from here, from Home or from the tray."
    };
    vec![Row::titled("No apps changed yet").caption(caption)]
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    sheet.list(mode_rows(model));
    sheet.heading("Add an app");
    sheet.list(vec![
        Row::titled("Choose an app")
            .caption("Pick from the apps open right now.")
            .control(Item::button(
                "Choose app\u{2026}",
                Tone::Standard,
                Action::ChooseApp,
            )),
    ]);
    sheet.heading("Apps you changed");
    sheet.list(rule_rows(model));
    sheet.note(
        "Code editors start off so Pith stays out of their own suggestions. Choose one above to turn it on.",
        Voice::Quiet,
    );
}
