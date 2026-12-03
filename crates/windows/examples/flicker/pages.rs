use pith_windows::Page;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::GetUpdateRect;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};

use crate::drive::{Child, children, send, wait};
use crate::scenarios::{Rig, go};

const COMPARED: [(&str, Page); 4] = [
    ("home", Page::Home),
    ("general", Page::General),
    ("memory", Page::Memory),
    ("model", Page::Model),
];
const IDLE_TICKS: u32 = 12;
const IDLE_SETTLE: u64 = 700;
const IDLE_GAP: u64 = 250;
const SLOW_GAP: u64 = 120;
const SLOW_NOTCHES: i32 = 20;
const FAST_GAP: u64 = 8;
const FAST_NOTCHES: i32 = 40;
const WHEEL_DELTA: i32 = 120;
const HOVER_GAP: u64 = 30;
const THUMB_EDGE: isize = 6;
const THUMB_GRAB: isize = 20;
const THUMB_STEPS: isize = 30;
const THUMB_LOGICAL_TRAVEL: isize = 240;
const LOGICAL_DPI: isize = 96;
const THUMB_HOVER: u64 = 200;
const THUMB_GAP: u64 = 16;
const MK_LBUTTON: usize = 1;
const SWITCH_ROUNDS: usize = 3;
const SWITCH_ORDER: [Option<Page>; 6] = [
    Some(Page::Home),
    None,
    Some(Page::Memory),
    None,
    Some(Page::General),
    None,
];

pub type Named = (String, Box<dyn Fn(&mut Rig)>);

fn notch(rig: &Rig, direction: i32, gap: u64) {
    let delta = (direction * WHEEL_DELTA) as i16 as u16 as usize;
    send(rig.hwnd, WM_MOUSEWHEEL, delta << 16, 0);
    wait(gap);
}

pub fn repaint_request(rig: &Rig, label: &str, tick: u64) {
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
    println!("REPAINT {label} tick {tick} asked {asked} percent of the window {percent}");
}

fn idle(rig: &mut Rig, page: Page, label: &str) {
    go(rig, page);
    wait(IDLE_SETTLE);
    for tick in 0..IDLE_TICKS {
        rig.window.refresh(&rig.config, &rig.overview);
        repaint_request(rig, label, u64::from(tick));
        wait(IDLE_GAP);
    }
}

fn scroll(rig: &mut Rig, page: Page, (notches, gap): (i32, u64)) {
    go(rig, page);
    for direction in [-1, 1] {
        for _ in 0..notches {
            notch(rig, direction, gap);
        }
    }
}

fn thumb(rig: &mut Rig, page: Page) {
    go(rig, page);
    let dpi = unsafe { GetDpiForWindow(rig.hwnd) } as isize;
    let px = |logical: isize| (logical * dpi + LOGICAL_DPI / 2) / LOGICAL_DPI;
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(rig.hwnd, &mut client);
    }
    let x = client.right as isize - px(THUMB_EDGE);
    let at = |y: isize| (y << 16) | (x & 0xFFFF);
    let (grab, travel) = (px(THUMB_GRAB), px(THUMB_LOGICAL_TRAVEL));
    send(rig.hwnd, WM_MOUSEMOVE, 0, at(grab));
    wait(THUMB_HOVER);
    send(rig.hwnd, WM_LBUTTONDOWN, MK_LBUTTON, at(grab));
    for round in 0..2 {
        for step in 0..=THUMB_STEPS {
            let along = if round == 0 { step } else { THUMB_STEPS - step };
            let y = grab + travel * along / THUMB_STEPS;
            send(rig.hwnd, WM_MOUSEMOVE, MK_LBUTTON, at(y));
            wait(THUMB_GAP);
        }
    }
    send(rig.hwnd, WM_LBUTTONUP, 0, at(grab));
    wait(THUMB_HOVER);
    send(rig.hwnd, WM_MOUSELEAVE, 0, 0);
    wait(THUMB_HOVER);
}

fn hover(rig: &mut Rig, page: Page) {
    go(rig, page);
    for control in children(rig.hwnd).into_iter().filter(Child::is_hoverable) {
        send(control.hwnd, WM_MOUSEMOVE, 0, 6);
        wait(HOVER_GAP);
        send(control.hwnd, WM_MOUSELEAVE, 0, 0);
        wait(HOVER_GAP);
    }
}

fn switch(rig: &mut Rig, page: Page) {
    for _ in 0..SWITCH_ROUNDS {
        for step in SWITCH_ORDER {
            go(rig, step.unwrap_or(page));
        }
    }
}

fn boxed(run: impl Fn(&mut Rig) + 'static) -> Box<dyn Fn(&mut Rig)> {
    Box::new(run)
}

pub fn scenarios() -> Vec<Named> {
    let mut found: Vec<Named> = Vec::new();
    for (label, page) in COMPARED {
        found.push((
            format!("idle-{label}"),
            boxed(move |rig| idle(rig, page, &format!("idle-{label}"))),
        ));
        found.push((
            format!("scroll-slow-{label}"),
            boxed(move |rig| scroll(rig, page, (SLOW_NOTCHES, SLOW_GAP))),
        ));
        found.push((
            format!("scroll-fast-{label}"),
            boxed(move |rig| scroll(rig, page, (FAST_NOTCHES, FAST_GAP))),
        ));
        found.push((format!("thumb-{label}"), boxed(move |rig| thumb(rig, page))));
        found.push((format!("hover-{label}"), boxed(move |rig| hover(rig, page))));
        found.push((
            format!("switch-{label}"),
            boxed(move |rig| switch(rig, page)),
        ));
    }
    found
}
