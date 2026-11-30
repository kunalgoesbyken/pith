use pith_core::{Config, Reach};
use pith_windows::{Onboarding, OnboardingEvent};

use crate::capture::{capture, park};

pub(crate) fn onboarding(name: &str, events: &[OnboardingEvent], dpi: u32, fallback: [u8; 3]) {
    let marker = std::env::temp_dir().join("pith-ui-shots-marker");
    let mut window =
        Onboarding::create(marker, false, &Reach::ThisPc, &Config::default().keymap()).unwrap();
    let hwnd = window.controls().window;
    park(hwnd, dpi);
    for event in events {
        window.event(event.clone());
    }
    capture(hwnd, name, fallback);
}

const SMALL_LAPTOP_DPI: u32 = 144;
const SMALL_LAPTOP_CLIENT_HEIGHT: i32 = 392;

pub(crate) fn onboarding_small_laptop(name: &str, fallback: [u8; 3]) {
    let marker = std::env::temp_dir().join("pith-ui-shots-marker");
    let mut window =
        Onboarding::create(marker, false, &Reach::ThisPc, &Config::default().keymap()).unwrap();
    let hwnd = window.controls().window;
    park(hwnd, SMALL_LAPTOP_DPI);
    window.event(OnboardingEvent::Ready);
    window.constrain_client(SMALL_LAPTOP_CLIENT_HEIGHT);
    capture(hwnd, name, fallback);
}
