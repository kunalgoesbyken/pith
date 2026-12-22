use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetGuiResources, GetProcessHandleCount, OpenProcess,
    PROCESS_QUERY_INFORMATION,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_DOWN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowW, GetClassNameW, GetDlgCtrlID, HWND_TOPMOST, PostMessageW,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetCursorPos, SetWindowPos, ShowWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL,
};
use windows::core::{BOOL, w};

use crate::common::{announced_role, window_rect, window_title};
use crate::ghost::Ghost;
use crate::report::Row;
use crate::sampler::Sampler;

mod models;

const HOME_CLASS: windows::core::PCWSTR = w!("PithHome");
const NOTEPAD_CLASS: windows::core::PCWSTR = w!("Notepad");
const READY_WAIT: Duration = Duration::from_secs(600);

static MISSED: AtomicUsize = AtomicUsize::new(0);

fn miss() {
    MISSED.fetch_add(1, Ordering::Relaxed);
}

pub fn missed() -> usize {
    MISSED.load(Ordering::Relaxed)
}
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
const CONFIG: &str =
    "model = \"small\"\nlong_memory = true\ncheck_updates = false\nhide_from_capture = false\n";
const BUTTON_CLASS: &str = "Button";
const CHECK_ROLE: i32 = 50002;
const RADIO_ROLE: i32 = 50013;
const ALL_PAGES: [(&str, i32); 8] = [
    ("Home", NAV_FIRST_ID),
    ("General", NAV_FIRST_ID + 1),
    ("Shortcuts", NAV_FIRST_ID + 2),
    ("Apps", NAV_FIRST_ID + 3),
    ("Model", NAV_FIRST_ID + 4),
    ("About", NAV_FIRST_ID + 5),
    ("Memory", NAV_FIRST_ID + 6),
    ("Privacy", NAV_FIRST_ID + 7),
];
const STEP_GAP: Duration = Duration::from_millis(40);
const DRAG_STEPS: i32 = 10;
const DRAG_PIXELS: i32 = 60;
const CAPTION_DROP: i32 = 15;
const EDGE_GRIP: i32 = 3;
const SCALE_STEPS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const GET_DPI_SCALE: i32 = -3;
const SET_DPI_SCALE: i32 = -4;
const RESIZE_FROM: (i32, i32) = (200, 150);
const FFMPEG_ARGS: [&str; 14] = [
    "-y",
    "-hide_banner",
    "-loglevel",
    "error",
    "-f",
    "gdigrab",
    "-framerate",
    "60",
    "-i",
    "desktop",
    "-c:v",
    "libx264",
    "-preset",
    "ultrafast",
];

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

impl Control {
    fn is_toggle(&self) -> bool {
        self.class == BUTTON_CLASS
            && matches!(announced_role(self.hwnd), Some(CHECK_ROLE | RADIO_ROLE))
    }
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
        self.watch_with(name, false, body)
    }

    fn watch_actions(&self, name: &str, body: impl FnOnce(&Sampler)) -> Row {
        self.watch_with(name, true, body)
    }

    fn watch_with(&self, name: &str, checked: bool, body: impl FnOnce(&Sampler)) -> Row {
        self.say(name);
        let sampler = if checked {
            Sampler::start_checked(self.target.clone(), self.page)
        } else {
            Sampler::start(self.target.clone(), self.page, 0)
        };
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
    hover_on(session, PAGES[0].1, "hover")
}

fn hover_on(session: &Session, page: i32, label: &str) -> Vec<Row> {
    session.go(page);
    let buttons: Vec<Control> = controls(session.window)
        .into_iter()
        .filter(|control| control.id >= PAGE_FIRST_ID && control.class == BUTTON_CLASS)
        .collect();
    let mut outside = session.watch(&format!("{label}-outside-the-control"), |sampler| {
        for button in &buttons {
            let Some(area) = models::reveal(session, button.hwnd) else {
                continue;
            };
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
        if models::reveal(session, button.hwnd).is_none() {
            println!(
                "LIVE hover {label} control {:?} could not be scrolled into view",
                window_title(button.hwnd)
            );
            continue;
        }
        let only = Arc::new(AtomicIsize::new(button.hwnd.0 as isize));
        let sampler = Sampler::start(only, session.page, 0);
        std::thread::sleep(HOVER_DWELL);
        let (x, y) = center(window_rect(button.hwnd));
        move_to(x, y);
        std::thread::sleep(HOVER_DWELL);
        park();
        std::thread::sleep(HOVER_DWELL);
        let report = sampler.finish();
        let size = window_rect(button.hwnd);
        println!(
            "LIVE hover {label} control {:?} {}x{} captures {} distinct {}",
            window_title(button.hwnd),
            size.right - size.left,
            size.bottom - size.top,
            report.captures,
            report.distinct
        );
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
        name: format!(
            "{label}-one-control (max distinct frames of any control; 3 is a clean in and out)"
        ),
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
    let ghost = Ghost::start();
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
    rows.push(ghost.finish("typing-elsewhere-ghost"));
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

#[repr(C)]
struct DpiGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    lowest: i32,
    current: i32,
    highest: i32,
}

#[repr(C)]
struct DpiSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    relative: i32,
}

fn set_scale(percent: u32) -> Result<String, String> {
    let (mut paths, mut modes) = (0u32, 0u32);
    unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes)
            .ok()
            .map_err(|error| format!("display sizes: {error}"))?;
    }
    let mut path_info = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode_info = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_info.as_mut_ptr(),
            &mut modes,
            mode_info.as_mut_ptr(),
            None,
        )
        .ok()
        .map_err(|error| format!("display config: {error}"))?;
    }
    let source = path_info.first().ok_or("no active display")?.sourceInfo;
    let header = |kind: i32, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size as u32,
        adapterId: source.adapterId,
        id: source.id,
    };
    let mut asked = DpiGet {
        header: header(GET_DPI_SCALE, size_of::<DpiGet>()),
        lowest: 0,
        current: 0,
        highest: 0,
    };
    let status = unsafe { DisplayConfigGetDeviceInfo(&mut asked.header) };
    if status != 0 {
        return Err(format!("reading the scale failed with {status}"));
    }
    let recommended = (-asked.lowest).max(0) as usize;
    let wanted = SCALE_STEPS
        .iter()
        .position(|step| *step == percent)
        .ok_or("unknown scale")?;
    let relative = (wanted as i32 - recommended as i32).clamp(asked.lowest, asked.highest);
    let change = DpiSet {
        header: header(SET_DPI_SCALE, size_of::<DpiSet>()),
        relative,
    };
    let status = unsafe { DisplayConfigSetDeviceInfo(&change.header) };
    if status != 0 {
        return Err(format!("setting the scale failed with {status}"));
    }
    Ok(format!(
        "recommended {}%, range {}..{}, was {}, set {relative}",
        SCALE_STEPS[recommended.min(SCALE_STEPS.len() - 1)],
        asked.lowest,
        asked.highest,
        asked.current
    ))
}

fn ease(from: (i32, i32), to: (i32, i32), steps: i32) {
    for step in 1..=steps {
        move_to(
            from.0 + (to.0 - from.0) * step / steps,
            from.1 + (to.1 - from.1) * step / steps,
        );
        std::thread::sleep(STEP_GAP);
    }
}

fn press() {
    send(&[input(MOUSEEVENTF_LEFTDOWN, 0)]);
}

fn release() {
    send(&[input(MOUSEEVENTF_LEFTUP, 0)]);
}

fn drag(from: (i32, i32), by: (i32, i32)) {
    move_to(from.0, from.1);
    std::thread::sleep(STEP_GAP);
    press();
    let to = (from.0 + by.0, from.1 + by.1);
    ease(from, to, DRAG_STEPS);
    ease(to, from, DRAG_STEPS);
    release();
    std::thread::sleep(STEP_GAP);
}

fn sweep_pages(session: &Session) -> Row {
    session.watch("sweep-pages-wheel-and-clicks", |_| {
        for (_, id) in ALL_PAGES {
            session.go(id);
            let (x, y) = center(window_rect(session.window));
            move_to(x, y);
            for step in [-1, -1, -1, -1, -1, -1, 1, 1, 1, 1, 1, 1] {
                wheel(step);
                std::thread::sleep(WHEEL_GAP);
            }
            let toggles: Vec<Control> = controls(session.window)
                .into_iter()
                .filter(|control| control.id >= PAGE_FIRST_ID && control.is_toggle())
                .collect();
            for toggle in toggles.iter().take(6) {
                click_at(center(window_rect(toggle.hwnd)));
                std::thread::sleep(Duration::from_millis(200));
            }
            park();
        }
    })
}

fn sweep_slider(session: &Session) -> Row {
    session.go(ALL_PAGES[1].1);
    session.watch("sweep-slider-drag", |_| {
        let track = controls(session.window)
            .into_iter()
            .find(|control| control.class == "PithSlider");
        if let Some(track) = track {
            let area = window_rect(track.hwnd);
            let left = (area.left + 4, (area.top + area.bottom) / 2);
            let right = (area.right - 4, left.1);
            for _ in 0..3 {
                move_to(left.0, left.1);
                press();
                ease(left, right, 20);
                ease(right, left, 20);
                release();
            }
        }
        park();
    })
}

fn sweep_window(session: &Session) -> Vec<Row> {
    let mut rows = Vec::new();
    place(session.window, RESIZE_FROM.0, RESIZE_FROM.1);
    std::thread::sleep(SETTLE);
    rows.push(session.watch("sweep-window-drag", |_| {
        for _ in 0..3 {
            let area = window_rect(session.window);
            drag((area.left + 200, area.top + CAPTION_DROP), (150, 80));
        }
        park();
    }));
    place(session.window, RESIZE_FROM.0, RESIZE_FROM.1);
    std::thread::sleep(SETTLE);
    rows.push(session.watch("sweep-window-resize-every-edge", |_| {
        for index in 0..8 {
            let area = window_rect(session.window);
            let (middle_x, middle_y) = center(area);
            let (left, right) = (area.left + EDGE_GRIP, area.right - EDGE_GRIP);
            let (top, bottom) = (area.top + EDGE_GRIP, area.bottom - EDGE_GRIP);
            let grips = [
                ((left, middle_y), (-DRAG_PIXELS, 0)),
                ((right, middle_y), (DRAG_PIXELS, 0)),
                ((middle_x, top), (0, -DRAG_PIXELS)),
                ((middle_x, bottom), (0, DRAG_PIXELS)),
                ((left, top), (-DRAG_PIXELS, -DRAG_PIXELS)),
                ((right, top), (DRAG_PIXELS, -DRAG_PIXELS)),
                ((left, bottom), (-DRAG_PIXELS, DRAG_PIXELS)),
                ((right, bottom), (DRAG_PIXELS, DRAG_PIXELS)),
            ];
            drag(grips[index].0, grips[index].1);
        }
        park();
    }));
    rows.push(session.watch("sweep-window-minimise-maximise", |_| {
        for state in [
            SW_MINIMIZE,
            SW_RESTORE,
            SW_MINIMIZE,
            SW_RESTORE,
            SW_MAXIMIZE,
            SW_RESTORE,
        ] {
            unsafe {
                let _ = ShowWindow(session.window, state);
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    }));
    place(session.window, 0, 0);
    rows
}

fn sweep_overlap(session: &Session, notepad: HWND) -> Row {
    session.go(ALL_PAGES[2].1);
    let row = session.watch("sweep-another-window-dragged-over", |sampler| {
        let area = window_rect(session.window);
        place(notepad, area.right - 100, area.top + 100);
        for _ in 0..3 {
            let top = window_rect(notepad);
            let grab = (top.left + 120, top.top + CAPTION_DROP);
            move_to(grab.0, grab.1);
            std::thread::sleep(STEP_GAP);
            press();
            for step in 1..=DRAG_STEPS * 3 {
                move_to(grab.0 - step * 25, grab.1 + step * 6);
                sampler.ignore(Some(window_rect(notepad)));
                std::thread::sleep(STEP_GAP);
            }
            release();
            place(notepad, area.right - 100, area.top + 100);
        }
        sampler.ignore(None);
        park();
    });
    place(notepad, 1000, 700);
    row
}

fn sweep(session: &Session, notepad: HWND) -> Vec<Row> {
    let mut rows = vec![sweep_pages(session), sweep_slider(session)];
    rows.extend(hover(session));
    rows.extend(sweep_window(session));
    rows.push(sweep_overlap(session, notepad));
    session.go(ALL_PAGES[2].1);
    rows.push(session.watch("sweep-idle", |_| {
        std::thread::sleep(Duration::from_secs(10))
    }));
    rows
}

const FLOOD_GAP: Duration = Duration::from_millis(6);
const FLOOD_POSTS: usize = 400;
const FLOOD_DELTA: i32 = 40;
const FLOOD_RUN: usize = 60;
const PRESSES: usize = 12;
const PRESS_HOLD: Duration = Duration::from_millis(120);
const RESIZE_STEPS: i32 = 40;
const MK_LBUTTON_FLAG: usize = 1;

fn post(hwnd: HWND, message: u32, wparam: usize, lparam: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), message, WPARAM(wparam), LPARAM(lparam));
    }
}

fn pause_precisely(span: Duration) {
    let until = Instant::now() + span;
    while Instant::now() < until {
        std::hint::spin_loop();
    }
}

fn wheel_wparam(direction: i32) -> usize {
    let delta = (direction * FLOOD_DELTA) as i16 as u16 as usize;
    delta << 16
}

fn flood_direction(post_number: usize) -> i32 {
    if (post_number / FLOOD_RUN).is_multiple_of(2) {
        -1
    } else {
        1
    }
}

fn wheel_flood(target: HWND) {
    for post_number in 0..FLOOD_POSTS {
        let direction = flood_direction(post_number);
        post(target, WM_MOUSEWHEEL, wheel_wparam(direction), 0);
        pause_precisely(FLOOD_GAP);
    }
}

fn watching(session: &Session, name: &str, control: HWND, body: impl FnOnce()) -> Row {
    session.say(name);
    let only = Arc::new(AtomicIsize::new(control.0 as isize));
    let sampler = Sampler::start(only, session.page, 0);
    std::thread::sleep(SETTLE);
    body();
    std::thread::sleep(SETTLE);
    Row {
        pass: "live".to_string(),
        name: name.to_string(),
        report: sampler.finish(),
    }
}

fn nav_control(session: &Session, id: i32) -> Option<HWND> {
    controls(session.window)
        .into_iter()
        .find(|control| control.id == id)
        .map(|control| control.hwnd)
}

fn first_toggle(session: &Session) -> Option<HWND> {
    controls(session.window)
        .into_iter()
        .find(|control| control.id >= PAGE_FIRST_ID && control.is_toggle())
        .map(|control| control.hwnd)
}

fn raw_floods(session: &Session) -> Vec<Row> {
    let mut rows = Vec::new();
    let sidebar = nav_control(session, ALL_PAGES[1].1);
    for (page, id) in ALL_PAGES {
        session.go(id);
        let roles: Vec<String> = controls(session.window)
            .into_iter()
            .filter(|control| control.id >= PAGE_FIRST_ID && control.class == BUTTON_CLASS)
            .map(|control| {
                let dialog_code = unsafe {
                    windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                        control.hwnd,
                        windows::Win32::UI::WindowsAndMessaging::WM_GETDLGCODE,
                        None,
                        None,
                    )
                }
                .0;
                format!(
                    "{}={:?}/{dialog_code:#x}",
                    control.id,
                    announced_role(control.hwnd)
                )
            })
            .collect();
        println!("LIVE roles on {page}: {}", roles.join(" "));
        if let Some(nav) = sidebar {
            rows.push(watching(
                session,
                &format!("raw-flood-window-{page}-sidebar-item"),
                nav,
                || wheel_flood(session.window),
            ));
        }
        if let Some(toggle) = first_toggle(session) {
            rows.push(watching(
                session,
                &format!("raw-flood-window-{page}-first-toggle"),
                toggle,
                || wheel_flood(session.window),
            ));
        }
    }
    session.go(ALL_PAGES[3].1);
    if let Some(nav) = sidebar {
        rows.push(watching(
            session,
            "raw-flood-over-sidebar-items",
            nav,
            || {
                let items: Vec<HWND> = (0..8)
                    .filter_map(|index| nav_control(session, NAV_FIRST_ID + index))
                    .collect();
                if items.is_empty() {
                    return;
                }
                for post_number in 0..FLOOD_POSTS {
                    let direction = flood_direction(post_number);
                    post(
                        items[post_number % items.len()],
                        WM_MOUSEWHEEL,
                        wheel_wparam(direction),
                        0,
                    );
                    pause_precisely(FLOOD_GAP);
                }
            },
        ));
    }
    rows
}

fn raw_presses(session: &Session) -> Vec<Row> {
    let mut rows = Vec::new();
    for (page, id) in [ALL_PAGES[0], ALL_PAGES[1]] {
        session.go(id);
        if let Some(toggle) = first_toggle(session) {
            rows.push(watching(
                session,
                &format!("raw-press-release-{page}-toggle"),
                toggle,
                || {
                    for _ in 0..PRESSES {
                        post(toggle, WM_LBUTTONDOWN, MK_LBUTTON_FLAG, 0x0005_0005);
                        std::thread::sleep(PRESS_HOLD);
                        post(toggle, WM_LBUTTONUP, 0, 0x0005_0005);
                        std::thread::sleep(Duration::from_millis(300));
                    }
                },
            ));
        }
    }
    rows
}

fn raw_resize(session: &Session) -> Vec<Row> {
    session.go(ALL_PAGES[0].1);
    let mut rows = Vec::new();
    if let Some(nav) = nav_control(session, ALL_PAGES[0].1) {
        rows.push(watching(session, "raw-resize-sidebar-item", nav, || {
            let area = window_rect(session.window);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            for step in (0..RESIZE_STEPS).chain((0..RESIZE_STEPS).rev()) {
                unsafe {
                    let _ = SetWindowPos(
                        session.window,
                        None,
                        0,
                        0,
                        width + step * 4,
                        height + step * 2,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        }));
    }
    rows
}

fn tap(key: VIRTUAL_KEY) {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send(&[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)]);
}

fn raw_sidebar(session: &Session) -> Vec<Row> {
    session.go(ALL_PAGES[0].1);
    let items: Vec<HWND> = (0..8)
        .filter_map(|index| nav_control(session, NAV_FIRST_ID + index))
        .collect();
    let mut rows = Vec::new();
    rows.push(session.watch("raw-sidebar-mouse-down-hold-up", |_| {
        for _ in 0..3 {
            for item in &items {
                let (x, y) = center(window_rect(*item));
                move_to(x, y);
                std::thread::sleep(Duration::from_millis(100));
                press();
                std::thread::sleep(Duration::from_millis(150));
                release();
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        park();
    }));
    for (name, index) in [("Home", 0usize), ("General", 1), ("Apps", 3)] {
        let Some(item) = items.get(index).copied() else {
            continue;
        };
        rows.push(watching(
            session,
            &format!("raw-sidebar-click-{name}-item"),
            item,
            || {
                for _ in 0..8 {
                    let (x, y) = center(window_rect(item));
                    move_to(x, y);
                    std::thread::sleep(Duration::from_millis(120));
                    press();
                    std::thread::sleep(Duration::from_millis(180));
                    release();
                    std::thread::sleep(Duration::from_millis(350));
                }
                park();
            },
        ));
    }
    rows.push(session.watch("raw-sidebar-arrow-keys", |_| {
        if let Some(first) = items.first() {
            click_at(center(window_rect(*first)));
            park();
        }
        for key in [VK_DOWN, VK_UP] {
            for _ in 0..items.len() {
                tap(key);
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }));
    rows
}

fn raw(session: &Session) -> Vec<Row> {
    let mut rows = raw_sidebar(session);
    rows.extend(raw_floods(session));
    rows.extend(raw_presses(session));
    rows.extend(raw_resize(session));
    rows
}

struct Recording {
    ffmpeg: Child,
}

fn start_recording(out: &str) -> Option<Recording> {
    let ffmpeg = std::env::var("FFMPEG").ok()?;
    let ffmpeg = Command::new(ffmpeg)
        .args(FFMPEG_ARGS)
        .args(["-crf", "30", "-pix_fmt", "yuv420p"])
        .arg(format!("{out}/screen.mp4"))
        .stdin(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    println!("RECORD {}", unix_millis());
    Some(Recording { ffmpeg })
}

fn stop_recording(recording: Option<Recording>) {
    use std::io::Write;
    if let Some(mut recording) = recording {
        if let Some(mut input) = recording.ffmpeg.stdin.take() {
            let _ = input.write_all(b"q");
        }
        let _ = recording.ffmpeg.wait();
    }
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
    let scale: u32 = crate::option("--scale").parse().unwrap_or(100);
    println!("LIVE scale {scale}: {:?}", set_scale(scale));
    std::thread::sleep(Duration::from_secs(4));
    let recording = std::env::args()
        .any(|argument| argument == "--record")
        .then(|| start_recording(out))
        .flatten();
    let pith = Command::new(exe).spawn().expect("start pith");
    let counts = watch_objects(pith.id());
    let window = find(HOME_CLASS, START_WAIT).expect("the Home window did not open");
    on_top(window);
    place(window, 0, 0);
    let area = window_rect(window);
    println!(
        "LIVE rect {} {} {} {}",
        area.left, area.top, area.right, area.bottom
    );
    println!("LIVE dpi of the window {}", unsafe {
        GetDpiForWindow(window)
    });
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
    if crate::wanted("--scenario", "raw") {
        rows.extend(raw(&session));
    }
    if crate::wanted("--scenario", "sweep") {
        rows.extend(sweep(&session, notepad_window));
    }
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
    if crate::wanted("--scenario", "modelpage") {
        rows.extend(models::page(&session));
    }
    if crate::wanted("--scenario", "models") {
        rows.extend(models::picker(&session));
    }
    session.say("done");
    let Session {
        mut pith, counts, ..
    } = session;
    stop_recording(recording);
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
        for line in text
            .lines()
            .filter(|line| line.contains("counters") || line.contains("paint failed"))
        {
            println!("PITHLOG {line}");
        }
    }
    rows
}
