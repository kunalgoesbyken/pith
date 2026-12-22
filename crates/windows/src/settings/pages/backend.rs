use std::path::Path;

use pith_core::{
    ACCURACY_CUTOFFS_PCT, Backend, IDLE_UNLOAD_CHOICES, InferenceRuntime, MEASURED_THREADS,
    Model as Stage, ModelPreset, RETRY_LABEL, Reach, SPEED_CUTOFFS_MS, Setting, Transfer,
    TrayCommand, thread_choices,
};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Meter, Row, Sheet, Voice};
use super::super::model::Model;
use super::{choice, switch};
use crate::ui::Tone;
use crate::ui::number;

const BYTES_PER_MB: u64 = 1_000_000;
const SELECTED: &str = "Selected";
const LOADING: &str = "Getting the model ready.";
const DOWNLOADING: &str = "Downloading:";
const IN_USE: &str = "\u{2713} In use";
const RECOMMENDED: &str = " Recommended for this PC.";
const PARTLY: &str = " Part of it is already downloaded.";
const SPEED: &str = "Speed";
const ACCURACY: &str = "Accuracy";
const SPEED_WORDS: [&str; SPEED_CUTOFFS_MS.len() + 1] =
    ["Very slow", "Slow", "Moderate", "Fast", "Very fast"];
const ACCURACY_WORDS: [&str; ACCURACY_CUTOFFS_PCT.len() + 1] = [
    "Most mistakes",
    "More mistakes",
    "Some mistakes",
    "Fewer mistakes",
    "Fewest mistakes",
];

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

fn meter(label: &str, words: &[&str], level: u8) -> Meter {
    Meter {
        label: label.to_string(),
        words: words.iter().map(|word| word.to_string()).collect(),
        level,
    }
}

fn meters(preset: ModelPreset) -> Vec<Meter> {
    let measured = &preset.entry().measured;
    vec![
        meter(SPEED, &SPEED_WORDS, measured.speed_bars()),
        meter(ACCURACY, &ACCURACY_WORDS, measured.accuracy_bars()),
    ]
}

fn measured_note() -> String {
    format!(
        "Speed is how long the model works per keystroke, and accuracy is how often a suggestion's first word is right. Both come from the same typing test for every model, on a test PC using {} CPU threads, so this PC may differ.",
        number(MEASURED_THREADS as u64)
    )
}

fn button(label: &str, preset: ModelPreset, action: Action) -> Item {
    let name = format!("{label}: {} model", preset.label());
    Item::button(label, Tone::Standard, action).named(&name)
}

enum RowState {
    InUse,
    Loading,
    Downloading(Transfer),
    Failed(String),
    Saved,
    Partial,
    Absent,
}

fn row_state(model: &Model, preset: ModelPreset) -> RowState {
    let models = &model.overview.models;
    if model.config.uses_preset(model.recommended, preset) {
        return match &models.stage {
            Stage::Ready => RowState::InUse,
            Stage::Loading => RowState::Loading,
            Stage::Downloading(transfer) => RowState::Downloading(*transfer),
            Stage::Failed(error) => RowState::Failed(error.clone()),
        };
    }
    if models.downloaded.contains(&preset) {
        RowState::Saved
    } else if models.partial.contains(&preset) {
        RowState::Partial
    } else {
        RowState::Absent
    }
}

fn preset_row(model: &Model, preset: ModelPreset) -> Row {
    let recommended = preset == model.recommended;
    let choose = Action::Apply(Setting::Model(preset));
    let delete = || button("Delete", preset, Action::Emit(UiEvent::DeleteModel(preset)));
    let download = || button("Download and use", preset, choose.clone());
    let row = Row::titled(preset.label())
        .reserving(
            vec![download(), delete()],
            &caption(preset, recommended, true),
        )
        .meters(meters(preset));
    let described = |partly| caption(preset, recommended, partly);
    match row_state(model, preset) {
        RowState::InUse => row.caption(&described(false)).status(IN_USE),
        RowState::Loading => row.caption(LOADING).status(SELECTED),
        RowState::Downloading(transfer) => row
            .caption(&format!("{DOWNLOADING} {}", transfer.describe()))
            .status(SELECTED),
        RowState::Failed(error) => row.voiced(&error, Voice::Alert).control(retry_button()),
        RowState::Saved => row
            .caption(&described(false))
            .buttons(vec![button("Use", preset, choose.clone()), delete()]),
        RowState::Partial => row
            .caption(&described(true))
            .buttons(vec![download(), delete()]),
        RowState::Absent => row.caption(&described(false)).control(download()),
    }
}

fn picker_rows(model: &Model) -> Vec<Row> {
    ModelPreset::ALL
        .into_iter()
        .map(|preset| preset_row(model, preset))
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn choose_file_button() -> Item {
    Item::button("Choose file", Tone::Standard, Action::ChooseModelFile)
        .named("Choose a model file")
}

fn retry_button() -> Item {
    Item::button(
        RETRY_LABEL,
        Tone::Primary,
        Action::Emit(UiEvent::Command(TrayCommand::Retry)),
    )
}

fn external_row(model: &Model, backend: &Backend) -> Row {
    let config = &model.config;
    let title = match (backend, config.reach()) {
        (Backend::Remote { .. }, Reach::Server(host)) => format!("Using the server at {host}"),
        (Backend::Remote { .. }, Reach::ThisPc) => "Using a server on this PC".to_string(),
        _ => "Using your own model file".to_string(),
    };
    let (caption, mut buttons) = match backend {
        Backend::File(path) => (
            file_name(path),
            vec![
                choose_file_button(),
                Item::button(
                    "Use the built-in models",
                    Tone::Standard,
                    Action::Apply(Setting::ModelPath(None)),
                ),
            ],
        ),
        _ => (
            "Change it in the settings file.".to_string(),
            vec![
                Item::button(
                    "Open file",
                    Tone::Standard,
                    Action::Emit(UiEvent::OpenConfigFile),
                )
                .named("Open settings file"),
            ],
        ),
    };
    let row = Row::titled(&title);
    match &model.overview.models.stage {
        Stage::Failed(error) => {
            buttons.insert(0, retry_button());
            row.voiced(error, Voice::Alert).buttons(buttons)
        }
        _ => row.caption(&caption).buttons(buttons),
    }
}

fn storage_rows(model: &Model) -> Vec<Row> {
    vec![
        Row::titled("Models folder")
            .caption(&model.overview.models.folder.display().to_string())
            .buttons(vec![
                Item::button("Change", Tone::Standard, Action::ChooseModelsFolder)
                    .named("Change models folder"),
                Item::button(
                    "Open",
                    Tone::Standard,
                    Action::Emit(UiEvent::OpenModelsFolder),
                )
                .named("Open models folder"),
            ]),
        Row::titled("Use your own model file")
            .caption("Run a model you already have instead of the list above.")
            .control(choose_file_button()),
    ]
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
    )
    .into_iter()
    .map(|item| item.enabled(config.inference_runtime != InferenceRuntime::Gpu))
    .collect();
    let mut rows = Vec::new();
    if config.remote_url.is_none()
        && (pith_infer::GPU_ENABLED || config.inference_runtime == InferenceRuntime::Gpu)
    {
        let runtimes = choice(
            [
                ("CPU".into(), InferenceRuntime::Cpu),
                ("GPU".into(), InferenceRuntime::Gpu),
            ],
            Some(config.inference_runtime),
            Setting::InferenceRuntime,
        );
        let models = &model.overview.models;
        let active = match (
            &models.stage,
            models.local_runtime,
            config.inference_runtime,
        ) {
            (Stage::Ready, Some(InferenceRuntime::Gpu), _) => "Using GPU",
            (Stage::Ready, Some(InferenceRuntime::Cpu), InferenceRuntime::Gpu) => {
                "Using CPU fallback"
            }
            (Stage::Ready, Some(InferenceRuntime::Cpu), _) => "Using CPU",
            _ => "",
        };
        let row = Row::titled("Run the model on")
            .caption(if pith_infer::GPU_ENABLED {
                "Uses the CPU if the GPU can't start the model."
            } else {
                "GPU requires a Pith build with GPU support."
            })
            .segments(runtimes);
        rows.push(if active.is_empty() {
            row
        } else {
            row.status(active)
        });
    }
    rows.extend([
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
    ]);
    rows
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    match model.config.backend(model.recommended) {
        Backend::Preset(_) => {
            sheet.list(picker_rows(model));
            sheet.note(&measured_note(), Voice::Quiet);
            sheet.heading("Model files");
            sheet.list(storage_rows(model));
        }
        external => sheet.list(vec![external_row(model, &external)]),
    }
    sheet.heading("Performance");
    sheet.list(performance_rows(model));
}
