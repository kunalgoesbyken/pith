use pith_core::{Rgb, Scheme, Transfer};
use pith_windows::{OnboardingEvent, force_dark_theme, release_resources};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::capture::OUT_DIR;
use crate::controls::states;
use crate::onboarding::{onboarding, onboarding_small_laptop};
use crate::overlay::overlay;
use crate::settings::{fits_small_laptop, pages, variants};

mod capture;
#[path = "../common/mod.rs"]
mod common;
mod controls;
mod onboarding;
mod overlay;
mod settings;

const DPIS: [u32; 3] = [96, 144, 192];

const APP_BACKDROPS: [[u8; 3]; 2] = [[0xFF; 3], [0x1E; 3]];
const OVERLAY_DPIS: [u32; 3] = [96, 144, 192];

const THEMES: [(&str, bool, Scheme); 2] = [
    ("light", false, Scheme::LIGHT),
    ("dark", true, Scheme::DARK),
];

fn bytes(color: Rgb) -> [u8; 3] {
    color.channels().map(|channel| channel as u8)
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    std::fs::create_dir_all(OUT_DIR).unwrap();
    let download = [OnboardingEvent::Progress(Transfer {
        done: 150_000_000,
        total: 397_000_000,
        bytes_per_second: Some(4_100_000),
    })];
    let ready = [OnboardingEvent::Ready];
    let failed = [OnboardingEvent::Failed(
        "the model could not be downloaded. Check your connection and start Pith again.".into(),
    )];
    for (theme, dark, scheme) in THEMES {
        let fallback = bytes(scheme.page);
        force_dark_theme(Some(dark));
        for dpi in DPIS {
            pages(&format!("{theme}-{dpi}"), dpi, fallback);
        }
        for dpi in [96, 144] {
            onboarding(
                &format!("onboarding-practice-{theme}-{dpi}"),
                &ready,
                dpi,
                fallback,
            );
        }
        for dpi in OVERLAY_DPIS {
            overlay(
                &format!("overlay-{theme}-{dpi}"),
                dark,
                dpi,
                APP_BACKDROPS[usize::from(dark)],
            );
        }
        states(&format!("states-{theme}"), fallback);
        variants(theme, fallback);
        fits_small_laptop(theme, fallback);
        onboarding_small_laptop(&format!("onboarding-laptop-1366x768-150-{theme}"), fallback);
        onboarding(
            &format!("onboarding-download-{theme}-96"),
            &download,
            96,
            fallback,
        );
        onboarding(
            &format!("onboarding-failed-{theme}-96"),
            &failed,
            96,
            fallback,
        );
    }
    release_resources();
}
