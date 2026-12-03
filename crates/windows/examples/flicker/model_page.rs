use pith_core::{Model, ModelPreset, Transfer};
use pith_windows::{ModelsView, Page};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::GetUpdateRect;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::drive::{click, wait};
use crate::pages::Named;
use crate::scenarios::{Rig, find, go};

const TICK_GAP: u64 = 250;
const TICKS: u64 = 24;
const BYTES_PER_SECOND: u64 = 4_100_000;
const SETTLE: u64 = 700;
const SHORT: u64 = 300;
const SWITCH_ROUNDS: usize = 4;
const PAGE_EVERY: u64 = 3;
const CANCEL_AFTER: u64 = 6;
const RETRY_TICKS: u64 = 4;
const OFFLINE: &str = "Could not reach Hugging Face. Check your internet connection, then retry.";
const DOWNLOADED: [ModelPreset; 3] = [
    ModelPreset::Lfm25Small,
    ModelPreset::Small,
    ModelPreset::Standard,
];

fn press(rig: &Rig, name: &str) {
    if let Some(control) = find(rig, |child| child.title == name) {
        click(control.hwnd);
    }
    wait(SHORT);
}

fn show(rig: &mut Rig, stage: Model) {
    rig.overview.models = ModelsView {
        downloaded: rig.overview.models.downloaded.clone(),
        stage,
    };
    rig.window.refresh(&rig.config, &rig.overview);
}

fn requested_area(rig: &Rig, label: &str, tick: u64) {
    let mut wanted = RECT::default();
    let mut client = RECT::default();
    let asked = unsafe { GetUpdateRect(rig.hwnd, Some(&mut wanted), false) }.as_bool();
    unsafe {
        let _ = GetClientRect(rig.hwnd, &mut client);
    }
    let share =
        |inner: RECT| i64::from(inner.right - inner.left) * i64::from(inner.bottom - inner.top);
    let percent = if asked {
        share(wanted) * 100 / share(client).max(1)
    } else {
        0
    };
    println!("MODELAREA {label} tick {tick} asked {asked} percent of the window {percent}");
}

fn start(rig: &mut Rig) {
    rig.overview.models.downloaded = DOWNLOADED.to_vec();
    rig.overview.models.stage = Model::Ready;
    go(rig, Page::Model);
}

fn progress(preset: ModelPreset, tick: u64) -> Transfer {
    let total = preset.spec().bytes;
    Transfer {
        done: total / TICKS * tick,
        total,
        bytes_per_second: Some(BYTES_PER_SECOND),
    }
}

fn ticks(rig: &mut Rig, preset: ModelPreset, label: &str, range: std::ops::Range<u64>) {
    for tick in range {
        let transfer = progress(preset, tick);
        show(rig, Model::Downloading(transfer));
        requested_area(rig, label, tick);
        wait(TICK_GAP);
    }
}

fn finish(rig: &mut Rig, preset: ModelPreset) {
    show(rig, Model::Loading);
    wait(SHORT);
    rig.overview.models.downloaded.push(preset);
    show(rig, Model::Ready);
    wait(SETTLE);
}

fn begin(rig: &mut Rig, preset: ModelPreset, button: &str) {
    press(rig, button);
    rig.config.model = Some(preset);
    show(rig, Model::Loading);
    wait(SHORT);
}

fn switch(rig: &mut Rig) {
    start(rig);
    for _ in 0..SWITCH_ROUNDS {
        press(rig, "Use: SmolLM2 360M model");
        wait(SETTLE);
        press(rig, "Use: Qwen3 0.6B model");
        wait(SETTLE);
    }
}

fn download(rig: &mut Rig) {
    start(rig);
    begin(
        rig,
        ModelPreset::Large,
        "Download and use: Qwen3 1.7B model",
    );
    ticks(rig, ModelPreset::Large, "download", 0..TICKS);
    finish(rig, ModelPreset::Large);
}

fn download_across_pages(rig: &mut Rig) {
    start(rig);
    begin(
        rig,
        ModelPreset::Large,
        "Download and use: Qwen3 1.7B model",
    );
    for tick in 0..TICKS {
        if tick % PAGE_EVERY == 0 {
            go(
                rig,
                if tick % (2 * PAGE_EVERY) == 0 {
                    Page::Home
                } else {
                    Page::Model
                },
            );
        }
        ticks(rig, ModelPreset::Large, "across-pages", tick..tick + 1);
    }
    go(rig, Page::Model);
    finish(rig, ModelPreset::Large);
}

fn cancel(rig: &mut Rig) {
    start(rig);
    begin(
        rig,
        ModelPreset::Large,
        "Download and use: Qwen3 1.7B model",
    );
    ticks(rig, ModelPreset::Large, "cancel", 0..CANCEL_AFTER);
    press(rig, "Use: Qwen3 0.6B model");
    rig.config.model = Some(ModelPreset::Standard);
    show(rig, Model::Loading);
    wait(SHORT);
    show(rig, Model::Ready);
    wait(SETTLE);
}

fn failure(rig: &mut Rig) {
    start(rig);
    begin(
        rig,
        ModelPreset::Large,
        "Download and use: Qwen3 1.7B model",
    );
    ticks(rig, ModelPreset::Large, "error", 0..CANCEL_AFTER);
    show(rig, Model::Failed(OFFLINE.to_string()));
    wait(SETTLE);
    press(rig, "Retry");
    show(rig, Model::Loading);
    wait(SHORT);
    ticks(rig, ModelPreset::Large, "retry", 0..RETRY_TICKS);
    finish(rig, ModelPreset::Large);
}

fn delete(rig: &mut Rig) {
    start(rig);
    for preset in [ModelPreset::Small, ModelPreset::Lfm25Small] {
        press(rig, &format!("Delete: {} model", preset.label()));
        rig.overview
            .models
            .downloaded
            .retain(|kept| *kept != preset);
        show(rig, Model::Ready);
        wait(SETTLE);
    }
}

fn boxed(run: fn(&mut Rig)) -> Box<dyn Fn(&mut Rig)> {
    Box::new(run)
}

pub fn scenarios() -> Vec<Named> {
    vec![
        ("model-switch".to_string(), boxed(switch)),
        ("model-download".to_string(), boxed(download)),
        (
            "model-download-across-pages".to_string(),
            boxed(download_across_pages),
        ),
        ("model-cancel".to_string(), boxed(cancel)),
        ("model-error".to_string(), boxed(failure)),
        ("model-delete".to_string(), boxed(delete)),
    ]
}
