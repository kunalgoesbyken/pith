use pith_core::{
    Backend, Config, IDLE_UNLOAD_CHOICES, Model as Stage, ModelPreset, RETRY_LABEL, Reach, Setting,
    TrayCommand, thread_choices,
};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet, Voice};
use super::super::model::Model;
use super::{choice, switch};
use crate::text::format::number;
use crate::ui::Tone;

const BYTES_PER_MB: u64 = 1_000_000;
const SELECTED: &str = "Selected";
const IN_USE: &str = "\u{2713} In use";
const RECOMMENDED: &str = " Recommended for this PC.";
const PARTLY: &str = " Part of it is already downloaded.";

fn megabytes(bytes: u64) -> u64 {
    (bytes + BYTES_PER_MB / 2) / BYTES_PER_MB
}

fn caption(preset: ModelPreset, recommended: bool, partly: bool) -> String {
    let entry = preset.entry();
    let mut text = format!(
        "{}. {} {} MB download, about {} MB of memory.",
        entry.maker,
        entry.about,
        number(megabytes(entry.spec.bytes)),
        number(entry.loaded_mib)
    );
    if partly {
        text.push_str(PARTLY);
    }
    if recommended {
        text.push_str(RECOMMENDED);
    }
    text
}

fn button(label: &str, preset: ModelPreset, action: Action) -> Item {
    let name = format!("{label}: {} model", preset.label());
    Item::button(label, Tone::Standard, action).named(&name)
}

fn preset_row(model: &Model, preset: ModelPreset) -> Row {
    let recommended = preset == model.recommended;
    let models = &model.overview.models;
    let in_use = model.config.uses_preset(model.recommended, preset);
    let saved = models.downloaded.contains(&preset);
    let partly = !in_use && !saved && models.partial.contains(&preset);
    let row = Row::titled(preset.label()).caption(&caption(preset, recommended, partly));
    if in_use {
        let ready = models.stage == Stage::Ready;
        return row.status(if ready { IN_USE } else { SELECTED });
    }
    let choose = Action::Apply(Setting::Model(preset));
    let delete = button("Delete", preset, Action::Emit(UiEvent::DeleteModel(preset)));
    match (saved, partly) {
        (true, _) => row.buttons(vec![button("Use", preset, choose), delete]),
        (false, true) => row.buttons(vec![button("Download and use", preset, choose), delete]),
        (false, false) => row.control(button("Download and use", preset, choose)),
    }
}

fn stage_row(model: &Model) -> Option<Row> {
    let name = model.config.preset(model.recommended).label();
    match &model.overview.models.stage {
        Stage::Ready => None,
        Stage::Loading => Some(Row::titled(&format!("Loading {name}"))),
        Stage::Downloading(transfer) => {
            Some(Row::titled(&format!("Downloading {name}")).caption(&transfer.describe()))
        }
        Stage::Failed(error) => Some(
            Row::titled(&format!("{name} could not start"))
                .voiced(error, Voice::Alert)
                .control(Item::button(
                    RETRY_LABEL,
                    Tone::Primary,
                    Action::Emit(UiEvent::Command(TrayCommand::Retry)),
                )),
        ),
    }
}

fn picker_rows(model: &Model) -> Vec<Row> {
    stage_row(model)
        .into_iter()
        .chain(
            ModelPreset::ALL
                .into_iter()
                .map(|preset| preset_row(model, preset)),
        )
        .collect()
}

fn external_row(config: &Config, backend: &Backend) -> Row {
    let title = match (backend, config.reach()) {
        (Backend::Remote { .. }, Reach::Server(host)) => format!("Using the server at {host}"),
        (Backend::Remote { .. }, Reach::ThisPc) => "Using a server on this PC".to_string(),
        _ => "Using your own model file".to_string(),
    };
    Row::titled(&title)
        .caption("Change it in the settings file.")
        .control(
            Item::button(
                "Open file",
                Tone::Standard,
                Action::Emit(UiEvent::OpenConfigFile),
            )
            .named("Open settings file"),
        )
}

fn idle_label(seconds: u64) -> String {
    match seconds {
        0 => "Never".to_string(),
        seconds => format!("{} min", number(seconds / 60)),
    }
}

fn thread_label(threads: usize) -> String {
    match threads {
        0 => "Auto".to_string(),
        threads => number(threads as u64),
    }
}

fn performance_rows(model: &Model) -> Vec<Row> {
    let config = &model.config;
    let idle = choice(
        IDLE_UNLOAD_CHOICES.map(|seconds| (idle_label(seconds), seconds)),
        Some(config.idle_unload_secs),
        Setting::IdleUnload,
    );
    let threads = choice(
        thread_choices(model.cores)
            .into_iter()
            .map(|threads| (thread_label(threads), threads)),
        Some(config.threads),
        Setting::Threads,
    );
    vec![
        Row::titled("Free memory when idle")
            .caption("Unloads the model after it sits unused.")
            .segments(idle),
        Row::titled("Pause on battery saver")
            .caption("Stops suggesting while Windows battery saver is on.")
            .control(switch(
                "Pause on battery saver",
                config.pause_on_battery_saver,
                Setting::BatterySaver,
            )),
        Row::titled("CPU threads")
            .caption("Auto picks a sensible number for this PC.")
            .segments(threads),
    ]
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    match model.config.backend(model.recommended) {
        Backend::Preset(_) => {
            sheet.list(picker_rows(model));
        }
        external => sheet.list(vec![external_row(&model.config, &external)]),
    }
    sheet.heading("Performance");
    sheet.list(performance_rows(model));
}
