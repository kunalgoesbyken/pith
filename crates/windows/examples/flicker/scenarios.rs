use pith_core::{Config, ModelPreset, Transfer};
use pith_windows::{MeaningView, Overview, Page, SettingsWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{
    SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, ShowWindow,
    WA_ACTIVE, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_SETTINGCHANGE,
};
use windows::core::w;

use crate::common::sample::sample_overview;
use crate::common::window_rect;
use crate::drive::{Child, children, click, send, wait};

const NAV_LIMIT: i32 = 160;
const PAGE_SETTLE: u64 = 120;
const CLICK_GAP: u64 = 90;
const FRAME_GAP: u64 = 16;
const TYPE_GAP: u64 = 55;
const HOVER_GAP: u64 = 30;
const DOWNLOAD_GAP: u64 = 250;
const DOWNLOAD_EVENTS: u64 = 12;
const MINIMIZED_FOR: u64 = 500;
const RESTORED_FOR: u64 = 700;
const WHEEL_DELTA: i32 = 120;
const WHEEL_STEPS: usize = 25;
const SLIDER_STEPS: i32 = 80;
const MK_LBUTTON: usize = 1;
const SIZE_STEP: i32 = 8;
const SIZE_STEPS: i32 = 40;
pub const MODEL_BYTES: u64 = 397_000_000;
const SEARCH_TEXT: &str = "meeting with priya about the budget";
const FACTS_TEXT: &str = "I live in Bengaluru\rMy manager is Priya\rSign-off: Thanks, Kunal";
const BACKSPACE: usize = 8;

pub struct Rig {
    pub window: SettingsWindow,
    pub hwnd: HWND,
    pub config: Config,
    pub overview: Overview,
}

fn config() -> Config {
    Config {
        blocked_apps: vec!["Slack".into(), "Figma".into(), "Notion".into()],
        allowed_apps: vec!["Code".into()],
        ghost_opacity: 70,
        max_words: 10,
        long_memory: true,
        hide_from_capture: false,
        memory_meaning: true,
        ..Config::default()
    }
}

pub fn open() -> Rig {
    let config = config();
    let overview = sample_overview();
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    let hwnd = window.hwnd();
    Rig {
        window,
        hwnd,
        config,
        overview,
    }
}

pub fn go(rig: &Rig, page: Page) {
    let nav = children(rig.hwnd)
        .into_iter()
        .find(|child| child.id < NAV_LIMIT && child.title == page.label());
    if let Some(nav) = nav {
        click(nav.hwnd);
    }
    wait(PAGE_SETTLE);
}

pub fn find(rig: &Rig, wanted: impl Fn(&Child) -> bool) -> Option<Child> {
    children(rig.hwnd).into_iter().find(wanted)
}

fn pages(rig: &mut Rig) {
    for _ in 0..3 {
        for page in Page::ALL {
            go(rig, page);
        }
    }
}

fn toggles(rig: &mut Rig) {
    for page in [
        Page::Home,
        Page::General,
        Page::Apps,
        Page::Model,
        Page::Privacy,
    ] {
        go(rig, page);
        let found: Vec<Child> = children(rig.hwnd)
            .into_iter()
            .filter(Child::is_toggle)
            .collect();
        for _ in 0..2 {
            for toggle in &found {
                click(toggle.hwnd);
                wait(CLICK_GAP);
            }
        }
    }
}

fn slider(rig: &mut Rig) {
    for page in Page::ALL {
        go(rig, page);
        let Some(track) = find(rig, |child| child.class == "PithSlider") else {
            continue;
        };
        let rect = window_rect(track.hwnd);
        let span = (rect.right - rect.left) as isize;
        send(track.hwnd, WM_LBUTTONDOWN, MK_LBUTTON, 4);
        for round in 0..2 {
            for step in 0..=SLIDER_STEPS {
                let at = if round == 0 {
                    step
                } else {
                    SLIDER_STEPS - step
                };
                let x = span * at as isize / SLIDER_STEPS as isize;
                send(track.hwnd, WM_MOUSEMOVE, MK_LBUTTON, x);
                wait(FRAME_GAP / 2);
            }
        }
        send(track.hwnd, WM_LBUTTONUP, 0, span / 2);
        wait(PAGE_SETTLE);
        return;
    }
}

fn wheel(rig: &Rig, direction: i32) {
    let delta = (direction * WHEEL_DELTA) as i16 as u16 as usize;
    send(rig.hwnd, WM_MOUSEWHEEL, delta << 16, 0);
    wait(FRAME_GAP);
}

fn scroll(rig: &mut Rig) {
    for page in [Page::Memory, Page::About, Page::Privacy] {
        go(rig, page);
        for _ in 0..WHEEL_STEPS {
            wheel(rig, -1);
        }
        for _ in 0..WHEEL_STEPS {
            wheel(rig, 1);
        }
    }
}

fn grow(rig: &Rig, by: i32) {
    let frame = window_rect(rig.hwnd);
    unsafe {
        let _ = SetWindowPos(
            rig.hwnd,
            None,
            0,
            0,
            frame.right - frame.left + by,
            frame.bottom - frame.top + by / 2,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    wait(FRAME_GAP);
}

fn resize(rig: &mut Rig) {
    for page in [Page::Home, Page::Memory] {
        go(rig, page);
        for _ in 0..SIZE_STEPS {
            grow(rig, SIZE_STEP);
        }
        for _ in 0..SIZE_STEPS {
            grow(rig, -SIZE_STEP);
        }
    }
}

fn hover(rig: &mut Rig) {
    for page in [Page::Home, Page::General, Page::Shortcuts, Page::Apps] {
        go(rig, page);
        for control in children(rig.hwnd).into_iter().filter(Child::is_hoverable) {
            send(control.hwnd, WM_MOUSEMOVE, 0, 6);
            wait(HOVER_GAP);
            send(control.hwnd, WM_MOUSELEAVE, 0, 0);
            wait(HOVER_GAP);
        }
    }
}

fn press(edit: &Child, key: usize) {
    send(edit.hwnd, WM_CHAR, key, 1);
    wait(TYPE_GAP);
}

fn typing(rig: &mut Rig) {
    for (page, text) in [(Page::Memory, SEARCH_TEXT), (Page::About, FACTS_TEXT)] {
        go(rig, page);
        let Some(edit) = find(rig, |child| child.class == "RICHEDIT50W") else {
            continue;
        };
        for character in text.encode_utf16() {
            press(&edit, usize::from(character));
        }
        for _ in text.encode_utf16() {
            press(&edit, BACKSPACE);
        }
    }
}

fn progress(rig: &mut Rig, done: u64) {
    rig.overview.status = format!("Downloading the model: {} MB", done / 1_000_000);
    rig.overview.memory.meaning = MeaningView::Downloading(Transfer {
        done,
        total: MODEL_BYTES,
        bytes_per_second: Some(4_100_000),
    });
    rig.window.refresh(&rig.config, &rig.overview);
    wait(DOWNLOAD_GAP);
}

fn download(rig: &mut Rig) {
    for page in [Page::Home, Page::Model, Page::Memory] {
        go(rig, page);
        for event in 0..DOWNLOAD_EVENTS {
            progress(rig, MODEL_BYTES / DOWNLOAD_EVENTS * event);
        }
    }
}

fn activation(rig: &mut Rig) {
    go(rig, Page::Home);
    for round in 0..20 {
        let state = if round % 2 == 0 {
            WA_INACTIVE
        } else {
            WA_ACTIVE
        };
        send(rig.hwnd, WM_ACTIVATE, state as usize, 0);
        wait(CLICK_GAP);
    }
}

fn retheme(rig: &mut Rig) {
    go(rig, Page::Home);
    for _ in 0..10 {
        send(
            rig.hwnd,
            WM_SETTINGCHANGE,
            0,
            w!("ImmersiveColorSet").as_ptr() as isize,
        );
        wait(DOWNLOAD_GAP);
    }
}

fn redraw(rig: &mut Rig) {
    go(rig, Page::General);
    for _ in 0..30 {
        unsafe {
            let _ = RedrawWindow(Some(rig.hwnd), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
        wait(FRAME_GAP * 2);
    }
}

fn minimize(rig: &mut Rig) {
    for _ in 0..5 {
        unsafe {
            let _ = ShowWindow(rig.hwnd, SW_MINIMIZE);
        }
        wait(MINIMIZED_FOR);
        unsafe {
            let _ = ShowWindow(rig.hwnd, SW_RESTORE);
        }
        wait(RESTORED_FOR);
    }
}

pub type Scenario = fn(&mut Rig);

pub const SETTINGS: [(&str, Scenario); 12] = [
    ("pages", pages),
    ("toggles", toggles),
    ("slider", slider),
    ("scroll", scroll),
    ("resize", resize),
    ("hover", hover),
    ("typing", typing),
    ("download", download),
    ("activation", activation),
    ("retheme", retheme),
    ("redraw", redraw),
    ("minimize", minimize),
];
