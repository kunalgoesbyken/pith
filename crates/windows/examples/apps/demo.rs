use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use pith_core::Action;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    CDS_TYPE, ChangeDisplaySettingsW, DEVMODE_FIELD_FLAGS, DEVMODEW, DM_BITSPERPEL,
    DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_DISPLAY_SETTINGS_MODE,
    EnumDisplaySettingsW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_RESTORE,
    SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
};
use windows::core::{PCWSTR, w};

use crate::common::{visible_bounds, window_rect};
use crate::input::{
    Pace, chord, click_center, press, raise, type_human, type_text, wait_for_window,
};
use crate::launch::{Target, launch, marker};
use crate::probe::Rig;
use crate::report::{App, Case, Field, Variant};

const SCREEN_WIDTH: u32 = 1920;
const SCREEN_HEIGHT: u32 = 1080;
const SCREEN_BITS: u32 = 32;
const FRAME_RATE: &str = "30";
const CAPTURE_CRF: &str = "16";
const MODE_SETTLE: Duration = Duration::from_secs(3);
const WINDOW_SETTLE: Duration = Duration::from_millis(1500);
const FRAME_SETTLE: Duration = Duration::from_millis(400);
const RECORDER_WARMUP: Duration = Duration::from_millis(1500);
const LEAD_IN: Duration = Duration::from_millis(900);
const LEAD_OUT: Duration = Duration::from_millis(1500);
const SHOWN_HOLD: Duration = Duration::from_millis(1300);
const ACCEPTED_HOLD: Duration = Duration::from_millis(900);
const KEY_SETTLE: Duration = Duration::from_millis(250);
const SHOW_WAIT: Duration = Duration::from_secs(45);
const INSERT_WAIT: Duration = Duration::from_secs(8);
const INTRO_SETTLE: Duration = Duration::from_secs(3);
const NOTEPAD_KEY: &str = r"HKCU\Software\Microsoft\Notepad";
const NOTEPAD_SETTINGS: [(&str, &str); 2] = [("iPointSize", "300"), ("fWrapLongLines", "1")];
const WARMUP_TEXT: &str = "Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms and they look good to";
const OPTIONAL_SHOW_WAIT: Duration = Duration::from_secs(6);
const EMAIL_INTRO: &str =
    "Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms";
const NOTEPAD_INTRO: &str = "Hi Sarah, thanks for sending the revised contract. I reviewed the payment terms and they look good to me.";
const PACE_SEED: u64 = 7;

const EMAIL_BEATS: [Beat; 3] = [
    Beat::required(" and they look good to"),
    Beat::required(" Let me know if that works for"),
    Beat::optional(" Thanks again for your"),
];

const NOTEPAD_BEATS: [Beat; 2] = [
    Beat::required(" Let me know if that works for"),
    Beat::optional(" Looking forward to hearing from"),
];

#[derive(Clone, Copy)]
struct Beat {
    text: &'static str,
    required: bool,
}

impl Beat {
    const fn required(text: &'static str) -> Self {
        Self {
            text,
            required: true,
        }
    }

    const fn optional(text: &'static str) -> Self {
        Self {
            text,
            required: false,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Clip {
    Email,
    Notepad,
}

impl Clip {
    pub fn from_arg(name: &str) -> Option<Self> {
        match name {
            "email" => Some(Clip::Email),
            "notepad" => Some(Clip::Notepad),
            _ => None,
        }
    }

    pub fn app(self) -> App {
        match self {
            Clip::Email => App::Chrome,
            Clip::Notepad => App::Notepad,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Clip::Email => "email",
            Clip::Notepad => "notepad",
        }
    }

    fn case(self) -> Case {
        match self {
            Clip::Email => Case {
                field: Field::Editable,
                variant: Variant::Compose,
            },
            Clip::Notepad => Case {
                field: Field::Native,
                variant: Variant::Default,
            },
        }
    }

    fn intro(self) -> &'static str {
        match self {
            Clip::Email => EMAIL_INTRO,
            Clip::Notepad => NOTEPAD_INTRO,
        }
    }

    fn beats(self) -> &'static [Beat] {
        match self {
            Clip::Email => &EMAIL_BEATS,
            Clip::Notepad => &NOTEPAD_BEATS,
        }
    }
}

pub struct Plan {
    pub clip: Clip,
    pub ffmpeg: PathBuf,
}

struct Screen {
    width: i32,
    height: i32,
}

fn modes() -> Vec<DEVMODEW> {
    let mut found = Vec::new();
    let mut index = 0;
    loop {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let read = unsafe {
            EnumDisplaySettingsW(PCWSTR::null(), ENUM_DISPLAY_SETTINGS_MODE(index), &mut mode)
        };
        if !read.as_bool() {
            return found;
        }
        found.push(mode);
        index += 1;
    }
}

fn describe(mode: &DEVMODEW) -> String {
    format!(
        "{}x{}x{}@{}",
        mode.dmPelsWidth, mode.dmPelsHeight, mode.dmBitsPerPel, mode.dmDisplayFrequency
    )
}

fn pick_mode(available: &[DEVMODEW]) -> Option<DEVMODEW> {
    available
        .iter()
        .find(|mode| {
            mode.dmPelsWidth == SCREEN_WIDTH
                && mode.dmPelsHeight == SCREEN_HEIGHT
                && mode.dmBitsPerPel == SCREEN_BITS
        })
        .or_else(|| {
            available
                .iter()
                .filter(|mode| mode.dmBitsPerPel == SCREEN_BITS)
                .max_by_key(|mode| mode.dmPelsWidth * mode.dmPelsHeight)
        })
        .copied()
}

fn current_screen() -> Screen {
    unsafe {
        Screen {
            width: GetSystemMetrics(SM_CXSCREEN),
            height: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}

pub fn prepare_screen() {
    let available = modes();
    let listing: Vec<String> = available.iter().map(describe).collect();
    println!("display modes: {}", listing.join(" "));
    if let Some(mut mode) = pick_mode(&available) {
        mode.dmFields = DEVMODE_FIELD_FLAGS(
            DM_PELSWIDTH.0 | DM_PELSHEIGHT.0 | DM_BITSPERPEL.0 | DM_DISPLAYFREQUENCY.0,
        );
        let changed = unsafe { ChangeDisplaySettingsW(Some(&mode), CDS_TYPE(0)) };
        println!("display mode {}: {changed:?}", describe(&mode));
        std::thread::sleep(MODE_SETTLE);
    }
    let screen = current_screen();
    println!("screen {}x{}", screen.width, screen.height);
}

fn hide_taskbar() {
    unsafe {
        if let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            let _ = ShowWindow(taskbar, SW_HIDE);
        }
    }
}

fn place(hwnd: HWND, left: i32, top: i32, width: i32, height: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            left,
            top,
            width,
            height,
            SWP_SHOWWINDOW,
        );
    }
    std::thread::sleep(FRAME_SETTLE);
}

fn fill_screen(hwnd: HWND, screen: &Screen) -> RECT {
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    }
    place(hwnd, 0, 0, screen.width, screen.height);
    let outer = window_rect(hwnd);
    let inner = visible_bounds(hwnd);
    let (left, top) = (inner.left - outer.left, inner.top - outer.top);
    let (right, bottom) = (outer.right - inner.right, outer.bottom - inner.bottom);
    place(
        hwnd,
        -left,
        -top,
        screen.width + left + right,
        screen.height + top + bottom,
    );
    visible_bounds(hwnd)
}

fn even(value: i32) -> i32 {
    value & !1
}

struct Recorder {
    child: Child,
}

impl Recorder {
    fn start(ffmpeg: &Path, region: RECT, out: &Path, log: &Path) -> Result<Self, String> {
        let size = format!(
            "{}x{}",
            even(region.right - region.left),
            even(region.bottom - region.top)
        );
        let stderr = File::create(log).map_err(|error| format!("ffmpeg log: {error}"))?;
        let child = Command::new(ffmpeg)
            .args(["-y", "-f", "gdigrab", "-framerate", FRAME_RATE])
            .args(["-draw_mouse", "0"])
            .args(["-offset_x", &region.left.to_string()])
            .args(["-offset_y", &region.top.to_string()])
            .args(["-video_size", &size, "-i", "desktop"])
            .args(["-c:v", "libx264", "-preset", "ultrafast"])
            .args(["-crf", CAPTURE_CRF, "-pix_fmt", "yuv420p"])
            .arg(out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .map_err(|error| format!("start ffmpeg: {error}"))?;
        println!("recording {size} at {},{}", region.left, region.top);
        std::thread::sleep(RECORDER_WARMUP);
        Ok(Self { child })
    }

    fn stop(mut self) -> Result<(), String> {
        if let Some(mut stdin) = self.child.stdin.take() {
            let _ = stdin.write_all(b"q");
        }
        let status = self
            .child
            .wait()
            .map_err(|error| format!("wait for ffmpeg: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("ffmpeg exited with {status}"))
        }
    }
}

fn clear_field() {
    chord(VK_CONTROL, VK_A);
    std::thread::sleep(KEY_SETTLE);
    press(VK_DELETE);
    std::thread::sleep(KEY_SETTLE);
}

fn warm_up(rig: &Rig, intro: &str) -> Result<(), String> {
    type_text(WARMUP_TEXT);
    rig.drain();
    let (_, latency) = rig.until_show();
    press(VK_ESCAPE);
    std::thread::sleep(KEY_SETTLE);
    clear_field();
    type_text(intro);
    rig.drain();
    let _ = rig.until_show_within(INTRO_SETTLE);
    press(VK_ESCAPE);
    std::thread::sleep(KEY_SETTLE);
    rig.drain();
    latency
        .map(|_| ())
        .ok_or_else(|| "the warm-up suggestion never showed".to_string())
}

fn configure_notepad() -> Result<(), String> {
    for (name, value) in NOTEPAD_SETTINGS {
        let status = Command::new("reg")
            .args(["add", NOTEPAD_KEY, "/v", name, "/t", "REG_DWORD"])
            .args(["/d", value, "/f"])
            .stdout(Stdio::null())
            .status()
            .map_err(|error| format!("reg add {name}: {error}"))?;
        if !status.success() {
            return Err(format!("reg add {name} exited with {status}"));
        }
    }
    Ok(())
}

fn keep(rig: &Rig) -> Result<(), String> {
    rig.drain();
    press(VK_TAB);
    let inserted = rig
        .until_insert(INSERT_WAIT)
        .ok_or_else(|| "Tab inserted nothing".to_string())?;
    println!("kept {inserted:?}");
    std::thread::sleep(ACCEPTED_HOLD);
    Ok(())
}

fn play(rig: &Rig, beat: Beat, pace: &mut Pace) -> Result<(), String> {
    type_human(beat.text, pace);
    rig.drain();
    let wait = if beat.required {
        SHOW_WAIT
    } else {
        OPTIONAL_SHOW_WAIT
    };
    let (seen, latency) = rig.until_show_within(wait);
    let Some(latency) = latency else {
        let missing = format!("no suggestion after {:?}", beat.text);
        if beat.required {
            return Err(missing);
        }
        println!("{missing}, skipped");
        return Ok(());
    };
    let shown = seen.iter().find_map(|action| match action {
        Action::Show { cuts, .. } => cuts.first().cloned(),
        _ => None,
    });
    println!(
        "{:?} -> {shown:?} after {} ms",
        beat.text,
        latency.as_millis()
    );
    std::thread::sleep(SHOWN_HOLD);
    keep(rig)
}

fn perform(rig: &Rig, plan: &Plan, hwnd: HWND, out: &Path) -> Result<(), String> {
    let screen = current_screen();
    hide_taskbar();
    let region = fill_screen(hwnd, &screen);
    raise(hwnd);
    std::thread::sleep(WINDOW_SETTLE);
    click_center(hwnd);
    std::thread::sleep(WINDOW_SETTLE);
    warm_up(rig, plan.clip.intro())?;
    let name = plan.clip.name();
    let recorder = Recorder::start(
        &plan.ffmpeg,
        region,
        &out.join(format!("{name}-capture.mkv")),
        &out.join(format!("{name}-ffmpeg.log")),
    )?;
    std::thread::sleep(LEAD_IN);
    let mut pace = Pace::new(PACE_SEED);
    let played = plan
        .clip
        .beats()
        .iter()
        .try_for_each(|beat| play(rig, *beat, &mut pace));
    std::thread::sleep(LEAD_OUT);
    let stopped = recorder.stop();
    played.and(stopped)
}

pub fn run(rig: &Rig, target: &Target, plan: &Plan, out: &Path) -> bool {
    let case = plan.clip.case();
    if matches!(plan.clip, Clip::Notepad)
        && let Err(error) = configure_notepad()
    {
        eprintln!("notepad settings: {error}");
        return false;
    }
    let launched = match launch(target, case) {
        Ok(launched) => launched,
        Err(error) => {
            eprintln!("launch: {error}");
            return false;
        }
    };
    let title = marker(target.app, case);
    let result = match wait_for_window(&title) {
        Some(hwnd) => perform(rig, plan, hwnd, out),
        None => Err(format!("no window titled `{title}`")),
    };
    launched.close(&title);
    match result {
        Ok(()) => true,
        Err(error) => {
            eprintln!("demo failed: {error}");
            false
        }
    }
}
