use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GetWindow, IsWindowVisible};

use crate::common::{overlay_window, window_rect};
use crate::report::Row;
use crate::sampler::Report;

const POLL: Duration = Duration::from_millis(1);

#[derive(Clone, Copy, PartialEq)]
struct Shape {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Shape {
    fn size(self) -> (i32, i32) {
        (self.width, self.height)
    }
}

#[derive(Default)]
struct Tally {
    shown: usize,
    empty: usize,
    jumps: usize,
    resized: usize,
    restacks: usize,
}

pub struct Ghost {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<Tally>,
}

fn watch(stop: &AtomicBool) -> Tally {
    let mut tally = Tally::default();
    let mut recent: Vec<Shape> = Vec::new();
    let mut above = None;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(POLL);
        let Some(hwnd) =
            overlay_window().filter(|hwnd| unsafe { IsWindowVisible(*hwnd).as_bool() })
        else {
            recent.clear();
            above = None;
            continue;
        };
        let rect = window_rect(hwnd);
        let shape = Shape {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        };
        tally.shown += 1;
        if shape.width <= 0 || shape.height <= 0 {
            tally.empty += 1;
        }
        if let [first, middle] = recent[..]
            && first == shape
            && middle != shape
        {
            if middle.size() == shape.size() {
                tally.jumps += 1;
            } else {
                tally.resized += 1;
            }
        }
        let now = unsafe { GetWindow(hwnd, GW_HWNDPREV) }.ok();
        if above.is_some_and(|before| before != now) {
            tally.restacks += 1;
        }
        above = Some(now);
        recent.push(shape);
        if recent.len() > 2 {
            recent.remove(0);
        }
    }
    tally
}

impl Ghost {
    pub fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || watch(&flag));
        Self { stop, handle }
    }

    pub fn finish(self, name: &str) -> Row {
        self.stop.store(true, Ordering::Relaxed);
        let tally = self.handle.join().unwrap();
        println!(
            "LIVE ghost {name} visible samples {} empty {} one-sample jumps {} one-sample size changes {} z-order changes {}",
            tally.shown, tally.empty, tally.jumps, tally.resized, tally.restacks
        );
        Row {
            pass: "live".to_string(),
            name: name.to_string(),
            report: Report {
                captures: tally.shown,
                flashes: tally.empty + tally.jumps + tally.resized,
                ..Report::default()
            },
        }
    }
}
