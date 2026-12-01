use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetGuiResources, GetProcessHandleCount, OpenProcess,
    PROCESS_QUERY_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowW, GetClassNameW, GetDlgCtrlID, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SetCursorPos, SetWindowPos,
};
use windows::core::{BOOL, w};

use crate::common::window_rect;
use crate::report::Row;
use crate::sampler::Sampler;

const HOME_CLASS: windows::core::PCWSTR = w!("PithHome");
const NOTEPAD_CLASS: windows::core::PCWSTR = w!("Notepad");
const READY_WAIT: Duration = Duration::from_secs(600);
const START_WAIT: Duration = Duration::from_secs(150);
const SETTLE: Duration = Duration::from_millis(1500);
const IDLE_FOR: Duration = Duration::from_secs(30);
const CHURN_FOR: Duration = Duration::from_secs(180);
const TYPE_FOR: Duration = Duration::from_secs(40);
const HOVER_DWELL: Duration = Duration::from_millis(500);
const WHEEL_GAP: Duration = Duration::from_millis(120);
const KEY_GAP: Duration = Duration::from_millis(70);
const GUI_EVERY: Duration = Duration::from_secs(1);
const NAV_FIRST_ID: i32 = 100;
const PAGE_FIRST_ID: i32 = 200;
const WHEEL_NOTCH: i32 = 120;
const TYPED: &str = "Thank you for your time. I wanted to follow up on the meeting about the budget and the new plan for next week. ";
const PAGES: [(&str, i32); 4] = [
    ("Shortcuts", NAV_FIRST_ID + 2),
    ("Home", NAV_FIRST_ID),
    ("General", NAV_FIRST_ID + 1),
    ("Memory", NAV_FIRST_ID + 6),
];
const CONFIG: &str = "model = \"small\"\nlong_memory = true\ncheck_updates = false\n";
const BUTTON_CLASS: &str = "Button";

fn environment(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set")))
}

fn prepare() {
    let data = environment("LOCALAPPDATA").join("Pith").join("data");
    let config = environment("APPDATA").join("Pith").join("config");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(data.join("onboarded"), "done").unwrap();
    let _ = std::fs::remove_file(log_path());
    std::fs::write(config.join("config.toml"), CONFIG).unwrap();
}

fn input(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key(unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs, size_of::<INPUT>() as i32);
    }
}

fn move_to(x: i32, y: i32) {
    unsafe {
        let _ = SetCursorPos(x, y);
    }
}

fn center(rect: RECT) -> (i32, i32) {
    ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2)
}

fn click_at((x, y): (i32, i32)) {
    move_to(x, y);
    send(&[input(MOUSEEVENTF_LEFTDOWN, 0), input(MOUSEEVENTF_LEFTUP, 0)]);
}

fn wheel(notches: i32) {
    send(&[input(MOUSEEVENTF_WHEEL, notches * WHEEL_NOTCH)]);
}

struct Control {
    hwnd: HWND,
    id: i32,
    class: String,
}

unsafe extern "system" fn collect(child: HWND, found: LPARAM) -> BOOL {
    let found = unsafe { &mut *(found.0 as *mut Vec<Control>) };
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(child, &mut name) } as usize;
    found.push(Control {
        hwnd: child,
        id: unsafe { GetDlgCtrlID(child) },
        class: String::from_utf16_lossy(&name[..length]),
    });
    BOOL(1)
}

fn controls(window: HWND) -> Vec<Control> {
    let mut found: Vec<Control> = Vec::new();
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM(&mut found as *mut Vec<Control> as isize),
        );
    }
    found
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
            windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

fn place(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn find(class: windows::core::PCWSTR, wait: Duration) -> Option<HWND> {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if let Ok(hwnd) = unsafe { FindWindowW(class, None) } {
            return Some(hwnd);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

fn primary_size() -> (i32, i32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    (info.rcMonitor.right, info.rcMonitor.bottom)
}

struct Sample {
    second: u64,
    step: String,
    gdi: u32,
    user: u32,
    handles: u32,
}

struct Counts {
    label: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<Vec<Sample>>,
}

fn watch_objects(pid: u32) -> Counts {
    let label = Arc::new(Mutex::new(String::from("start")));
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, flag) = (label.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        let began = Instant::now();
        let mut samples = Vec::new();
        let process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, pid) }.ok();
        while !flag.load(Ordering::Relaxed) {
            if let Some(process) = process {
                let gdi = unsafe { GetGuiResources(process, GR_GDIOBJECTS) };
                let user = unsafe { GetGuiResources(process, GR_USEROBJECTS) };
                let mut handles = 0u32;
                unsafe {
                    let _ = GetProcessHandleCount(process, &mut handles);
                }
                samples.push(Sample {
                    second: began.elapsed().as_secs(),
                    step: shared.lock().unwrap().clone(),
                    gdi,
                    user,
                    handles,
                });
            }
            std::thread::sleep(GUI_EVERY);
        }
        if let Some(process) = process {
            unsafe {
                let _ = CloseHandle(process);
            }
        }
        samples
    });
    Counts {
        label,
        stop,
        thread,
    }
}

struct Session {
    pith: Child,
    window: HWND,
    target: Arc<AtomicIsize>,
    page: u32,
    counts: Counts,
}

impl Session {
    fn say(&self, text: &str) {
        *self.counts.label.lock().unwrap() = text.to_string();
        println!("LIVE {} {text}", unix_millis());
    }

    fn go(&self, id: i32) {
        let nav = controls(self.window)
            .into_iter()
            .find(|control| control.id == id);
        if let Some(nav) = nav {
            click_at(center(window_rect(nav.hwnd)));
            park();
        }
        std::thread::sleep(SETTLE);
    }

    fn watch(&self, name: &str, body: impl FnOnce(&Sampler)) -> Row {
        self.say(name);
        let sampler = Sampler::start(self.target.clone(), self.page, 0);
        std::thread::sleep(SETTLE);
        body(&sampler);
        std::thread::sleep(SETTLE);
        Row {
            pass: "live".to_string(),
            name: name.to_string(),
            report: sampler.finish(),
        }
    }
}

fn unix_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

fn park() {
    let (width, height) = primary_size();
    move_to(width - 4, height - 4);
}

fn idle(session: &Session) -> Vec<Row> {
    PAGES
        .iter()
        .map(|(page, id)| {
            session.go(*id);
            session.watch(&format!("idle-{page}"), |_| std::thread::sleep(IDLE_FOR))
        })
        .collect()
}

fn hover(session: &Session) -> Vec<Row> {
    session.go(PAGES[0].1);
    let buttons: Vec<Control> = controls(session.window)
        .into_iter()
        .filter(|control| control.id >= PAGE_FIRST_ID && control.class == BUTTON_CLASS)
        .collect();
    let mut outside = session.watch("hover-outside-the-control", |sampler| {
        for button in &buttons {
            let area = window_rect(button.hwnd);
            sampler.ignore(Some(area));
            move_to(center(area).0, center(area).1);
            std::thread::sleep(HOVER_DWELL);
            park();
            std::thread::sleep(HOVER_DWELL);
        }
        sampler.ignore(None);
    });
    outside.name = format!("{} ({} controls)", outside.name, buttons.len());
    let mut worst = crate::sampler::Report::default();
    for button in &buttons {
        let only = Arc::new(AtomicIsize::new(button.hwnd.0 as isize));
        let sampler = Sampler::start(only, session.page, 0);
        std::thread::sleep(HOVER_DWELL);
        let (x, y) = center(window_rect(button.hwnd));
        move_to(x, y);
        std::thread::sleep(HOVER_DWELL);
        park();
        std::thread::sleep(HOVER_DWELL);
        let report = sampler.finish();
        worst.flashes += report.flashes;
        worst.captures += report.captures;
        if report.distinct > worst.distinct {
            worst.distinct = report.distinct;
            worst.worst = report.worst;
            worst.worst_score = report.worst_score;
            worst.worst_index = report.worst_index;
            worst.worst_rule = report.worst_rule;
            worst.worst_white = report.worst_white;
        }
    }
    let control = Row {
        pass: "live".to_string(),
        name: "hover-one-control (max distinct frames of any control; 3 is a clean in and out)"
            .to_string(),
        report: worst,
    };
    vec![outside, control]
}

fn wheel_page(session: &Session) -> Row {
    session.go(PAGES[0].1);
    let (x, y) = center(window_rect(session.window));
    session.watch("wheel", |_| {
        move_to(x, y);
        for step in [-1, 1] {
            for _ in 0..10 {
                wheel(step);
                std::thread::sleep(WHEEL_GAP);
            }
        }
        park();
    })
}

fn typing(session: &Session, notepad: HWND) -> Vec<Row> {
    let mut rows = Vec::new();
    for (page, id) in [PAGES[0], PAGES[1]] {
        session.go(id);
        rows.push(session.watch(&format!("typing-elsewhere-{page}"), |_| {
            click_at(center(window_rect(notepad)));
            let until = Instant::now() + TYPE_FOR;
            while Instant::now() < until {
                for unit in TYPED.encode_utf16() {
                    send(&[key(unit, KEYBD_EVENT_FLAGS(0)), key(unit, KEYEVENTF_KEYUP)]);
                    std::thread::sleep(KEY_GAP);
                }
            }
        }));
    }
    rows
}

fn churn(session: &Session) -> Row {
    session.watch("churn", |_| {
        let until = Instant::now() + CHURN_FOR;
        let (x, y) = center(window_rect(session.window));
        while Instant::now() < until {
            for (_, id) in PAGES {
                session.go(id);
                let buttons: Vec<Control> = controls(session.window)
                    .into_iter()
                    .filter(|control| control.id >= PAGE_FIRST_ID && control.class == BUTTON_CLASS)
                    .collect();
                for button in buttons.iter().take(6) {
                    let (bx, by) = center(window_rect(button.hwnd));
                    move_to(bx, by);
                    std::thread::sleep(Duration::from_millis(150));
                }
                move_to(x, y);
                for step in [-1, -1, -1, 1, 1, 1] {
                    wheel(step);
                    std::thread::sleep(WHEEL_GAP);
                }
                park();
            }
        }
    })
}

fn objects_table(samples: &[Sample]) -> String {
    let mut text =
        String::from("| second | step | GDI | USER | handles |\n|---|---|---|---|---|\n");
    for sample in samples.iter().step_by(5) {
        text.push_str(&format!(
            "| {} | {} | {} | {} | {} |
",
            sample.second, sample.step, sample.gdi, sample.user, sample.handles
        ));
    }
    let gdi: Vec<u32> = samples.iter().map(|sample| sample.gdi).collect();
    let (low, high) = (
        gdi.iter().min().copied().unwrap_or(0),
        gdi.iter().max().copied().unwrap_or(0),
    );
    text.push_str(&format!(
        "\nGDI objects: first {} last {} min {low} max {high} (rows every 5 s)\n",
        gdi.first().copied().unwrap_or(0),
        gdi.last().copied().unwrap_or(0),
    ));
    text
}

fn log_path() -> PathBuf {
    environment("LOCALAPPDATA")
        .join("Pith")
        .join("data")
        .join("pith.log")
}

fn wait_ready() {
    let until = Instant::now() + READY_WAIT;
    while Instant::now() < until {
        let ready = std::fs::read_to_string(log_path()).is_ok_and(|text| text.contains(" ready ("));
        if ready {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    println!("LIVE the model was not ready after {READY_WAIT:?}");
}

pub fn run(exe: &Path, page: u32, out: &str) -> Vec<Row> {
    prepare();
    let pith = Command::new(exe).spawn().expect("start pith");
    let counts = watch_objects(pith.id());
    let window = find(HOME_CLASS, START_WAIT).expect("the Home window did not open");
    on_top(window);
    place(window, 0, 0);
    let target = Arc::new(AtomicIsize::new(window.0 as isize));
    let session = Session {
        pith,
        window,
        target,
        page,
        counts,
    };
    wait_ready();
    std::thread::sleep(Duration::from_secs(5));
    let (width, _) = primary_size();
    let mut notepad = Command::new("notepad.exe").spawn().expect("start notepad");
    let notepad_window =
        find(NOTEPAD_CLASS, Duration::from_secs(30)).expect("notepad did not open");
    on_top(notepad_window);
    place(notepad_window, width / 2 + 300, 120);
    let mut rows = Vec::new();
    if crate::wanted("--scenario", "idle") {
        rows.extend(idle(&session));
    }
    if crate::wanted("--scenario", "hover") {
        rows.extend(hover(&session));
    }
    if crate::wanted("--scenario", "wheel") {
        rows.push(wheel_page(&session));
    }
    if crate::wanted("--scenario", "typing") {
        rows.extend(typing(&session, notepad_window));
    }
    if crate::wanted("--scenario", "churn") {
        rows.push(churn(&session));
    }
    session.say("done");
    let Session {
        mut pith, counts, ..
    } = session;
    let _ = notepad.kill();
    let _ = notepad.wait();
    let _ = pith.kill();
    let _ = pith.wait();
    counts.stop.store(true, Ordering::Relaxed);
    let samples = counts.thread.join().unwrap();
    let table = objects_table(&samples);
    println!("{table}");
    let csv: String = samples
        .iter()
        .map(|sample| {
            format!(
                "{},{},{},{},{}
",
                sample.second, sample.step, sample.gdi, sample.user, sample.handles
            )
        })
        .collect();
    let _ = std::fs::write(format!("{out}/objects.csv"), csv);
    let _ = std::fs::write(format!("{out}/objects.md"), table);
    let log = environment("LOCALAPPDATA")
        .join("Pith")
        .join("data")
        .join("pith.log");
    if let Ok(text) = std::fs::read_to_string(log) {
        for line in text.lines().filter(|line| line.contains("counters")) {
            println!("PITHLOG {line}");
        }
    }
    rows
}
