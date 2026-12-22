use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::thread::JoinHandle;

use pith_core::{Config, Reach, Transfer};
use pith_windows::{Onboarding, OnboardingEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WM_CHAR,
};

#[path = "../common/mod.rs"]
mod common;
mod drive;
mod ghost;
mod layout_check;
mod live;
mod model_page;
mod pages;
mod report;
mod sampler;
mod scenarios;

use drive::{send, wait};
use report::Row;
use sampler::Sampler;
use scenarios::{Rig, SETTINGS};

const OUT_DIR: &str = "target/flicker";
const LEAD: u64 = 300;
const SETTLE: u64 = 500;
const OPEN_CYCLES: usize = 6;
const OPEN_HOLD: u64 = 700;
const OPEN_GAP: u64 = 200;
const DOWNLOAD_GAP: u64 = 250;
const DOWNLOAD_EVENTS: u64 = 40;
const TICK_REPAINT_LIMIT: f32 = 0.2;
const FIRST_STEADY_TICK: u64 = 2;
const MODEL_BYTES: u64 = 397_000_000;
const PRACTICE_TEXT: &str = " the team on friday about the new plan";
const TYPE_GAP: u64 = 55;
const ACTION_SCENARIOS: [&str; 5] = [
    "model-switch",
    "model-download",
    "model-cancel",
    "model-error",
    "model-delete",
];
const LIGHT_PAGE: u32 = 0xFBF8F2;
const DARK_PAGE: u32 = 0x25221E;

#[derive(Clone, Copy)]
struct Pass {
    theme: &'static str,
    dark: bool,
    load: bool,
}

impl Pass {
    fn label(self) -> String {
        let load = if self.load { "loaded" } else { "idle" };
        format!("{}-{load}", self.theme)
    }

    fn page(self) -> u32 {
        if self.dark { DARK_PAGE } else { LIGHT_PAGE }
    }
}

const PASSES: [Pass; 4] = [
    Pass {
        theme: "dark",
        dark: true,
        load: false,
    },
    Pass {
        theme: "light",
        dark: false,
        load: false,
    },
    Pass {
        theme: "dark",
        dark: true,
        load: true,
    },
    Pass {
        theme: "light",
        dark: false,
        load: true,
    },
];

struct Load {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Load {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let count = std::thread::available_parallelism().map_or(2, usize::from);
        let threads = (0..count)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        std::hint::black_box(0u64.wrapping_sub(1));
                    }
                })
            })
            .collect();
        Self { stop, threads }
    }

    fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads {
            let _ = thread.join();
        }
    }
}

fn on_top(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn watch(pass: Pass, name: &str, target: &Arc<AtomicIsize>, body: impl FnOnce()) -> Row {
    let sampler = if name == "onboarding-open" {
        Sampler::start_opening(target.clone(), pass.page())
    } else if ACTION_SCENARIOS.contains(&name) {
        Sampler::start_checked(target.clone(), pass.page())
    } else {
        Sampler::start(
            target.clone(),
            pass.page(),
            option("--frames").parse().unwrap_or(0),
        )
    };
    wait(LEAD);
    body();
    wait(LEAD);
    Row {
        pass: pass.label(),
        name: name.to_string(),
        report: sampler.finish(),
    }
}

fn aim(target: &AtomicIsize, hwnd: HWND) {
    target.store(hwnd.0 as isize, Ordering::Relaxed);
}

fn settings_rows(pass: Pass, target: &Arc<AtomicIsize>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut every: Vec<pages::Named> = SETTINGS
        .into_iter()
        .map(|(name, scenario)| {
            (
                name.to_string(),
                Box::new(scenario) as Box<dyn Fn(&mut Rig)>,
            )
        })
        .collect();
    every.extend(pages::scenarios());
    every.extend(model_page::scenarios());
    for (name, scenario) in every
        .into_iter()
        .filter(|(name, _)| wanted("--scenario", name))
    {
        let mut rig = scenarios::open();
        on_top(rig.hwnd);
        aim(target, rig.hwnd);
        rig.window.show();
        wait(SETTLE);
        rows.push(watch(pass, &name, target, || scenario(&mut rig)));
        target.store(0, Ordering::Relaxed);
        drop(rig);
        wait(OPEN_GAP);
    }
    rows
}

fn open_close(pass: Pass, target: &Arc<AtomicIsize>) -> Row {
    watch(pass, "open-close", target, || {
        for _ in 0..OPEN_CYCLES {
            let rig = scenarios::open();
            on_top(rig.hwnd);
            aim(target, rig.hwnd);
            rig.window.show();
            wait(OPEN_HOLD);
            target.store(0, Ordering::Relaxed);
            drop(rig);
            wait(OPEN_GAP);
        }
    })
}

static OVERPAINTED: AtomicUsize = AtomicUsize::new(0);

fn say_tick_repaints(pass: Pass, shares: &[f32]) {
    let worst = shares.iter().copied().fold(0.0, f32::max);
    let over = shares
        .iter()
        .filter(|share| **share > TICK_REPAINT_LIMIT)
        .count();
    println!(
        "REPAINT {} onboarding-download ticks={} worst={:.3} limit={TICK_REPAINT_LIMIT} over={over}",
        pass.label(),
        shares.len(),
        worst
    );
    OVERPAINTED.fetch_add(over, Ordering::Relaxed);
}

fn onboarding_rows(pass: Pass, target: &Arc<AtomicIsize>) -> Vec<Row> {
    let marker = std::env::temp_dir().join("pith-flicker-marker");
    let mut window =
        Onboarding::create(marker, false, &Reach::ThisPc, &Config::default().keymap()).unwrap();
    let controls = window.controls();
    on_top(controls.window);
    aim(target, controls.window);
    let mut rows = vec![watch(pass, "onboarding-open", target, || {
        window.show();
        wait(OPEN_HOLD);
    })];
    rows.push(watch(pass, "onboarding-download", target, || {
        let mut shares = Vec::new();
        for event in 0..DOWNLOAD_EVENTS {
            let done = MODEL_BYTES / DOWNLOAD_EVENTS * event;
            window.event(OnboardingEvent::Progress(Transfer {
                done,
                total: MODEL_BYTES,
                bytes_per_second: Some(4_100_000),
            }));
            if event >= FIRST_STEADY_TICK {
                shares.push(drive::pending_share(controls.window));
            }
            wait(DOWNLOAD_GAP);
        }
        window.event(OnboardingEvent::Loading);
        wait(OPEN_HOLD);
        say_tick_repaints(pass, &shares);
    }));
    rows.push(watch(pass, "onboarding-practice", target, || {
        window.event(OnboardingEvent::Ready);
        wait(OPEN_HOLD);
        for character in PRACTICE_TEXT.encode_utf16() {
            send(controls.practice, WM_CHAR, usize::from(character), 1);
            wait(TYPE_GAP);
        }
    }));
    target.store(0, Ordering::Relaxed);
    rows
}

pub(crate) fn option(flag: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
        .unwrap_or_default()
}

fn wanted(flag: &str, value: &str) -> bool {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == flag)
        .is_none_or(|pair| pair[1].split(',').any(|item| item == value))
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let strict = std::env::args().any(|argument| argument == "--strict");
    let layout_strict = std::env::args().any(|argument| argument == "--layout-strict");
    let out = Some(option("--out"))
        .filter(|out| !out.is_empty())
        .unwrap_or(OUT_DIR.to_string());
    std::fs::create_dir_all(&out).unwrap();
    if let live_exe = option("--live")
        && !live_exe.is_empty()
    {
        let page = if option("--theme") == "light" {
            LIGHT_PAGE
        } else {
            DARK_PAGE
        };
        let load = std::env::args().any(|a| a == "--load").then(Load::start);
        let rows = live::run(std::path::Path::new(&live_exe), page, &out);
        if let Some(load) = load {
            load.stop();
        }
        let flashes = report::publish(&rows, &out);
        let native = rows
            .iter()
            .map(|row| row.report.native_frames)
            .sum::<usize>();
        let no_native = std::env::args().any(|argument| argument == "--no-native");
        let broken = layout_strict
            && (report::layout_faults(&rows) > 0
                || live::missed() > 0
                || OVERPAINTED.load(Ordering::Relaxed) > 0);
        if (strict && flashes > 0) || (no_native && native > 0) || broken {
            std::process::exit(1);
        }
        return;
    }
    let target = Arc::new(AtomicIsize::new(0));
    let mut rows = Vec::new();
    for pass in PASSES
        .into_iter()
        .filter(|pass| wanted("--pass", &pass.label()))
    {
        pith_windows::force_dark_theme(Some(pass.dark));
        let load = pass.load.then(Load::start);
        rows.extend(settings_rows(pass, &target));
        if wanted("--scenario", "open-close") {
            rows.push(open_close(pass, &target));
        }
        if wanted("--scenario", "onboarding") {
            rows.extend(onboarding_rows(pass, &target));
        }
        if let Some(load) = load {
            load.stop();
        }
    }
    pith_windows::release_resources();
    let flashes = report::publish(&rows, &out);
    let broken = layout_strict
        && (report::layout_faults(&rows) > 0 || OVERPAINTED.load(Ordering::Relaxed) > 0);
    if (strict && flashes > 0) || broken {
        std::process::exit(1);
    }
}
