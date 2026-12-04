use pith_core::ModelPreset;

use super::*;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::common::{screenshot, window_title};
use crate::sampler::{moved_on, stable, stable_before_press};

const MODEL_PAGE: i32 = NAV_FIRST_ID + 4;
const HOME_PAGE: i32 = NAV_FIRST_ID;
const MEMORY_PAGE: i32 = NAV_FIRST_ID + 6;
const GENERAL_PAGE: i32 = NAV_FIRST_ID + 1;
const SLOW_GAP: Duration = Duration::from_millis(250);
const SLOW_NOTCHES: i32 = 20;
const FAST_GAP: Duration = Duration::from_millis(15);
const FAST_NOTCHES: i32 = 30;
const THUMB_EDGE: i32 = 6;
const THUMB_GRAB: i32 = 20;
const THUMB_TRAVEL: i32 = 240;
const LOGICAL_DPI: i32 = 96;
const THUMB_DWELL: Duration = Duration::from_millis(300);
const THUMB_STEPS: i32 = 30;
const WHEEL_WHILE_HOT: usize = 5;
const SWITCH_ROUNDS: usize = 10;
const SWITCH_PAUSE: Duration = Duration::from_millis(300);
const TITLE_GUARD: i32 = 70;
const EDGE_GUARD: i32 = 24;
const REVEAL_TRIES: usize = 60;
const DOWNLOAD_WAIT: Duration = Duration::from_secs(900);
const SWITCH_WAIT: Duration = Duration::from_secs(180);
const CANCEL_AFTER: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_secs(1);
const FLIP_EVERY: Duration = Duration::from_millis(1200);
const SNAP_DIRECTORY: &str = "snaps";
const QUIET: Duration = Duration::from_millis(500);

pub(super) fn reveal(session: &Session, control: HWND) -> Option<RECT> {
    let frame = window_rect(session.window);
    let mut last = None;
    for _ in 0..REVEAL_TRIES {
        let area = window_rect(control);
        let above = area.top < frame.top + TITLE_GUARD;
        let below = area.bottom > frame.bottom - EDGE_GUARD;
        if !above && !below {
            return Some(area);
        }
        if last == Some((area.top, area.bottom)) {
            return None;
        }
        last = Some((area.top, area.bottom));
        let (x, y) = center(frame);
        move_to(x, y);
        wheel(if above { 1 } else { -1 });
        std::thread::sleep(WHEEL_GAP);
    }
    None
}

fn reveal_and_click(session: &Session, title: &str) -> bool {
    click_control(session, title, false)
}

fn press_marked(session: &Session, title: &str) -> bool {
    let pressed = click_control(session, title, true);
    if !pressed {
        miss();
    }
    pressed
}

fn click_control(session: &Session, title: &str, marked: bool) -> bool {
    let Some(control) = controls(session.window)
        .into_iter()
        .find(|control| window_title(control.hwnd) == title)
    else {
        println!("LIVE no control named {title:?}");
        return false;
    };
    let Some(area) = reveal(session, control.hwnd) else {
        println!("LIVE {title:?} could not be scrolled into view");
        return false;
    };
    if marked {
        std::thread::sleep(QUIET);
        stable_before_press(area);
    }
    click_at(center(area));
    park();
    true
}

fn settled() {
    std::thread::sleep(SETTLE);
    stable();
}

fn moving_on() {
    std::thread::sleep(SETTLE);
    moved_on();
}

fn show_together(session: &Session, upper: &str, lower: &str) {
    for title in [upper, lower, upper] {
        if let Some(control) = controls(session.window)
            .into_iter()
            .find(|control| window_title(control.hwnd) == title)
        {
            reveal(session, control.hwnd);
        }
    }
}

fn ready_lines(preset: ModelPreset) -> usize {
    let needle = format!("ready ({})", preset.spec().file);
    std::fs::read_to_string(log_path()).map_or(0, |text| {
        text.lines().filter(|line| line.contains(&needle)).count()
    })
}

fn wait_for_ready(preset: ModelPreset, before: usize, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if ready_lines(preset) > before {
            return true;
        }
        std::thread::sleep(POLL);
    }
    println!("LIVE {} was not ready after {limit:?}", preset.label());
    miss();
    false
}

fn snap(session: &Session, name: &str) {
    let directory = format!("{}/{SNAP_DIRECTORY}", crate::option("--out"));
    let _ = std::fs::create_dir_all(&directory);
    screenshot(
        window_rect(session.window),
        Path::new(&format!("{directory}/{name}.png")),
    );
}

fn wheel_run(session: &Session, (notches, gap): (i32, Duration), mid: &str) {
    let (x, y) = center(window_rect(session.window));
    move_to(x, y);
    for step in [-1, 1] {
        for notch in 0..notches {
            wheel(step);
            std::thread::sleep(gap);
            if step == -1 && notch == notches / 2 {
                snap(session, mid);
            }
        }
    }
    park();
}

fn client_area(window: HWND) -> RECT {
    let mut area = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        let _ = GetClientRect(window, &mut area);
        let _ = ClientToScreen(window, &mut origin);
    }
    RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + area.right,
        bottom: origin.y + area.bottom,
    }
}

fn thumb_spot(session: &Session) -> ((i32, i32), (i32, i32)) {
    let dpi = unsafe { GetDpiForWindow(session.window) } as i32;
    let px = |logical: i32| (logical * dpi + LOGICAL_DPI / 2) / LOGICAL_DPI;
    let area = client_area(session.window);
    let from = (area.right - px(THUMB_EDGE), area.top + px(THUMB_GRAB));
    (from, (from.0, from.1 + px(THUMB_TRAVEL)))
}

fn thumb_drag(session: &Session) {
    let (from, to) = thumb_spot(session);
    move_to(from.0, from.1);
    std::thread::sleep(THUMB_DWELL);
    press();
    ease(from, to, THUMB_STEPS);
    ease(to, from, THUMB_STEPS);
    release();
    std::thread::sleep(THUMB_DWELL);
    park();
}

fn thumb_hover(session: &Session) {
    let (from, _) = thumb_spot(session);
    move_to(from.0, from.1);
    std::thread::sleep(THUMB_DWELL);
    park();
    std::thread::sleep(THUMB_DWELL);
}

fn thumb_wheel_while_hot(session: &Session) {
    let (from, _) = thumb_spot(session);
    move_to(from.0, from.1);
    std::thread::sleep(THUMB_DWELL);
    for _ in 0..WHEEL_WHILE_HOT {
        wheel(-1);
        std::thread::sleep(WHEEL_GAP);
    }
    std::thread::sleep(THUMB_DWELL);
    snap(session, "model-scrollbar-pointer-still-after-wheel");
    park();
    std::thread::sleep(THUMB_DWELL);
}

fn flip_pages(session: &Session) {
    for _ in 0..SWITCH_ROUNDS {
        for id in [MODEL_PAGE, HOME_PAGE, MODEL_PAGE, MEMORY_PAGE] {
            session.go(id);
            std::thread::sleep(SWITCH_PAUSE);
        }
    }
}

pub fn page(session: &Session) -> Vec<Row> {
    let mut rows = Vec::new();
    session.go(MODEL_PAGE);
    rows.push(session.watch("model-idle", |_| std::thread::sleep(IDLE_FOR)));
    session.go(MODEL_PAGE);
    rows.push(session.watch("model-wheel-slow", |_| {
        wheel_run(session, (SLOW_NOTCHES, SLOW_GAP), "model-wheel-slow-midway");
    }));
    session.go(MODEL_PAGE);
    rows.push(session.watch("model-wheel-fast", |_| {
        wheel_run(session, (FAST_NOTCHES, FAST_GAP), "model-wheel-fast-midway");
    }));
    for (id, label) in [
        (MODEL_PAGE, "model"),
        (GENERAL_PAGE, "general"),
        (MEMORY_PAGE, "memory"),
    ] {
        session.go(id);
        rows.push(session.watch(&format!("{label}-scrollbar-hover"), |_| {
            thumb_hover(session)
        }));
        session.go(id);
        rows.push(session.watch(&format!("{label}-scrollbar-drag"), |_| thumb_drag(session)));
    }
    session.go(MODEL_PAGE);
    rows.push(session.watch("model-scrollbar-wheel-while-hot", |_| {
        thumb_wheel_while_hot(session)
    }));
    session.go(MODEL_PAGE);
    rows.extend(hover_on(session, MODEL_PAGE, "model-hover"));
    rows.push(session.watch("model-page-switch", |_| flip_pages(session)));
    rows
}

fn choose(session: &Session, title: &str, preset: ModelPreset, limit: Duration) -> bool {
    let before = ready_lines(preset);
    let pressed = press_marked(session, title);
    settled();
    let done = pressed && wait_for_ready(preset, before, limit);
    moving_on();
    done
}

fn switch_models(session: &Session, back: ModelPreset) -> Row {
    session.go(MODEL_PAGE);
    session.watch_actions("model-switch-use", |_| {
        let small = ModelPreset::Small;
        choose(
            session,
            &format!("Use: {} model", small.label()),
            small,
            SWITCH_WAIT,
        );
        snap(session, "model-after-switch");
        choose(
            session,
            &format!("Use: {} model", back.label()),
            back,
            SWITCH_WAIT,
        );
    })
}

fn download_one(session: &Session, preset: ModelPreset, name: &str) -> Row {
    session.go(MODEL_PAGE);
    session.watch_actions(name, |_| {
        let before = ready_lines(preset);
        press_marked(
            session,
            &format!("Download and use: {} model", preset.label()),
        );
        settled();
        std::thread::sleep(Duration::from_secs(4));
        snap(session, &format!("{name}-in-progress"));
        wait_for_ready(preset, before, DOWNLOAD_WAIT);
        moving_on();
    })
}

fn download_across_pages(session: &Session, preset: ModelPreset) -> Row {
    session.go(MODEL_PAGE);
    session.watch("model-download-across-pages", |_| {
        let before = ready_lines(preset);
        reveal_and_click(
            session,
            &format!("Download and use: {} model", preset.label()),
        );
        let until = Instant::now() + DOWNLOAD_WAIT;
        let mut id = HOME_PAGE;
        while Instant::now() < until && ready_lines(preset) <= before {
            session.go(id);
            id = if id == HOME_PAGE {
                MODEL_PAGE
            } else {
                HOME_PAGE
            };
            std::thread::sleep(FLIP_EVERY);
        }
        session.go(MODEL_PAGE);
    })
}

fn cancel_download(session: &Session, big: ModelPreset, back: ModelPreset) -> Row {
    session.go(MODEL_PAGE);
    let download = format!("Download and use: {} model", big.label());
    let take_back = format!("Use: {} model", back.label());
    show_together(session, &take_back, &download);
    session.watch_actions("model-cancel-download", |_| {
        press_marked(session, &download);
        settled();
        std::thread::sleep(CANCEL_AFTER);
        snap(session, "model-cancel-in-progress");
        moving_on();
        choose(session, &take_back, back, SWITCH_WAIT);
        snap(session, "model-cancelled-part-offers-delete");
        press_marked(session, &format!("Delete: {} model", big.label()));
        settled();
        snap(session, "model-cancelled-part-deleted");
    })
}

fn delete_models(session: &Session, doomed: &[ModelPreset]) -> Row {
    session.go(MODEL_PAGE);
    session.watch_actions("model-delete", |_| {
        for preset in doomed {
            press_marked(session, &format!("Delete: {} model", preset.label()));
            settled();
        }
        snap(session, "model-after-delete");
    })
}

pub fn picker(session: &Session) -> Vec<Row> {
    let small = ModelPreset::Small;
    let (lfm, granite, big) = (
        ModelPreset::Lfm25Small,
        ModelPreset::Granite4,
        ModelPreset::Large,
    );
    let mut rows = vec![download_one(session, lfm, "model-download")];
    rows.push(switch_models(session, lfm));
    rows.push(download_across_pages(session, granite));
    rows.push(cancel_download(session, big, small));
    rows.push(delete_models(session, &[lfm, granite]));
    rows
}
