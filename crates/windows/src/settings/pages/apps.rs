use pith_core::{AppCatalog, AppText, AppsMode, Setting};

use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::{choice, switch};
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

const TEXT_INTRO: &str = "Choose what Pith keeps from an app. Not kept: Pith still suggests as you type but keeps nothing from the app. Private: the same, and suggestions here never use text kept from other apps.";

const TITLES_INTRO: &str = "Pith keeps nothing from a window when its title has one of these words, in any language. Suggestions there still work. Capital letters do not matter.";

const HIDDEN_NOTE: &str = "Private windows and sign-in pages in Chrome, Edge, Firefox, Brave, Opera and Vivaldi are always kept out of what Pith remembers, in the languages those browsers ship. Turn Pith off in an app to stop it reading there at all.";

fn text_caption(level: Option<AppText>) -> &'static str {
    match level {
        Some(AppText::NotKept) => "Pith keeps nothing from this app. Suggestions here still work.",
        Some(AppText::Private) => {
            "Pith keeps nothing from this app, and suggestions here use nothing kept from other apps."
        }
        Some(AppText::Normal) => "Pith reads and saves from this app as usual.",
        None => {
            "Suggestions here use nothing kept from other apps, but Pith still saves from it. Pick Private to also stop saving."
        }
    }
}

fn text_apps(model: &Model) -> Vec<String> {
    let config = &model.config;
    config.apps.distinct(
        &[
            config.memory_skip_apps.clone(),
            config.memory_unused_apps.clone(),
        ]
        .concat(),
    )
}

fn text_row(model: &Model, app: &str) -> Row {
    let config = &model.config;
    let name = config.apps.display_name(app);
    let level = config.app_text(app);
    let segments = choice(
        AppText::ALL.map(|level| (level.label().to_string(), level)),
        level,
        |level| Setting::AppText(app.to_string(), level),
    );
    let segments = segments
        .into_iter()
        .zip(AppText::ALL)
        .map(|(item, level)| item.named(&format!("{} for {name}", level.label())))
        .collect();
    Row::titled(&name)
        .caption(text_caption(level))
        .segments(segments)
}

fn text_rows(model: &Model) -> Vec<Row> {
    let rows: Vec<Row> = text_apps(model)
        .iter()
        .map(|app| text_row(model, app))
        .collect();
    if rows.is_empty() {
        return vec![
            Row::titled("No apps set apart yet").caption("Apps you choose above appear here."),
        ];
    }
    rows
}

fn title_rows(model: &Model) -> Vec<Row> {
    let rows: Vec<Row> = model
        .config
        .private_titles
        .iter()
        .map(|word| {
            Row::titled(word)
                .caption("Pith keeps nothing from windows with this word in the title.")
                .control(
                    Item::button(
                        "Remove",
                        Tone::Standard,
                        Action::Apply(Setting::ShowTitle(word.clone())),
                    )
                    .named(&format!("Remove {word}")),
                )
        })
        .collect();
    if rows.is_empty() {
        return vec![
            Row::titled("No window words yet").caption("Words you add below appear here."),
        ];
    }
    rows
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
    sheet.heading("What Pith remembers from each app");
    sheet.list(vec![
        Row::titled("Set an app apart").caption(TEXT_INTRO).control(
            Item::button(
                "Choose app\u{2026}",
                Tone::Standard,
                Action::ChooseHiddenApp,
            )
            .named("Choose app to keep out"),
        ),
    ]);
    sheet.list(text_rows(model));
    sheet.heading("Windows to keep out");
    sheet.note(TITLES_INTRO, Voice::Quiet);
    sheet.list(title_rows(model));
    sheet.field((Field::Hide, "Window word"), "", 1);
    sheet.list(vec![Row::titled("Keep these windows out").buttons(vec![
        Item::button("Add", Tone::Primary, Action::SaveHidden).named("Add window word"),
    ])]);
    sheet.note(HIDDEN_NOTE, Voice::Quiet);
}
