use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CAPTUREBLT, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic, IsWindow, IsWindowVisible};

use crate::common::bitmap_info;
use crate::layout_check::{Mark, Recording, Segment, analyse, segments};

const STRIDE: usize = 3;
const WHITE_MIN: u8 = 250;
const BLANK: f32 = 0.9;
const JUMP: f32 = 0.25;
const COLLAPSE: f32 = 0.4;
const PRESENTED: f32 = 0.5;
const WINDOW: usize = 3;
const KEPT_FLASHES: usize = 3;
const THIRD: f32 = 0.3;
const BUTTON_FACE: u32 = 0x00F0_F0F0;
const NATIVE_SHARE: f32 = 0.02;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

static CAPTURED: AtomicUsize = AtomicUsize::new(0);
static MARKS: Mutex<Vec<Mark>> = Mutex::new(Vec::new());
static MARKED: AtomicBool = AtomicBool::new(false);

fn mark(judged: bool, press: Option<RECT>) {
    MARKS.lock().unwrap().push(Mark {
        index: CAPTURED.load(Ordering::Relaxed),
        at: Instant::now(),
        judged,
        press,
    });
    MARKED.store(true, Ordering::Relaxed);
}

pub fn stable() {
    mark(true, None);
}

pub fn stable_before_press(control: RECT) {
    mark(false, Some(control));
}

pub fn moved_on() {
    mark(false, None);
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub white: f32,
    pub face: f32,
    pub page: f32,
    pub solid: f32,
    hash: u64,
}

pub struct Frame {
    pub stats: Stats,
    pub size: (i32, i32),
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    White,
    Jump,
    Solid,
    Collapse,
    Bare,
}

#[derive(Default)]
pub struct Report {
    pub captures: usize,
    pub distinct: usize,
    pub flashes: usize,
    pub white_frames: usize,
    pub bare_frames: usize,
    pub native_frames: usize,
    pub worst_white: f32,
    pub worst_score: f32,
    pub worst_index: usize,
    pub worst_rule: Option<Rule>,
    pub worst: Option<(Frame, Option<Frame>)>,
    pub flagged: Vec<(usize, Frame)>,
    pub checked: bool,
    pub segments: Vec<Segment>,
    pub unpresented: usize,
    pub unpresented_frame: Option<Frame>,
    pub presented_after: Option<Duration>,
}

struct Grab {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut c_void,
    size: (i32, i32),
}

impl Grab {
    fn new(size: (i32, i32)) -> Self {
        let info = bitmap_info(size.0, size.1);
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let mut bits = std::ptr::null_mut();
            let bitmap =
                CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let previous = SelectObject(memory, bitmap.into());
            Self {
                screen,
                memory,
                bitmap,
                previous,
                bits,
                size,
            }
        }
    }

    fn read(&self, origin: (i32, i32)) -> Vec<u8> {
        unsafe {
            let _ = BitBlt(
                self.memory,
                0,
                0,
                self.size.0,
                self.size.1,
                Some(self.screen),
                origin.0,
                origin.1,
                SRCCOPY | CAPTUREBLT,
            );
            let bytes = (self.size.0 * self.size.1 * 4) as usize;
            let mut pixels = std::slice::from_raw_parts(self.bits as *const u8, bytes).to_vec();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel[3] = u8::MAX;
            }
            pixels
        }
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory);
            ReleaseDC(None, self.screen);
        }
    }
}

fn client_on_screen(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || IsIconic(hwnd).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
        {
            return None;
        }
    }
    let mut area = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut area);
    }
    let mut origin = POINT::default();
    unsafe {
        let _ = ClientToScreen(hwnd, &mut origin);
    }
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    (width > 0 && height > 0).then_some((origin.x, origin.y, width, height))
}

fn masked(mask: Option<RECT>, column: usize, row: usize) -> bool {
    mask.is_some_and(|area| {
        (area.left..area.right).contains(&(column as i32))
            && (area.top..area.bottom).contains(&(row as i32))
    })
}

fn measure(pixels: &[u8], size: (i32, i32), page: u32, mask: Option<RECT>) -> Stats {
    let (width, height) = (size.0 as usize, size.1 as usize);
    let (mut white, mut on_page, mut face, mut total) = (0usize, 0usize, 0usize, 0usize);
    let mut colors: HashMap<u32, usize> = HashMap::new();
    let mut hash = FNV_OFFSET;
    for row in (0..height).step_by(STRIDE) {
        for column in (0..width).step_by(STRIDE) {
            if masked(mask, column, row) {
                continue;
            }
            let at = (row * width + column) * 4;
            let [blue, green, red, _] =
                [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]];
            let color = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
            total += 1;
            white += usize::from(red >= WHITE_MIN && green >= WHITE_MIN && blue >= WHITE_MIN);
            on_page += usize::from(color == page);
            face += usize::from(color == BUTTON_FACE);
            *colors.entry(color).or_default() += 1;
            hash = (hash ^ u64::from(color)).wrapping_mul(FNV_PRIME);
        }
    }
    let share = |count: usize| count as f32 / total.max(1) as f32;
    let solid = colors
        .iter()
        .filter(|(color, _)| **color != page)
        .map(|(_, count)| share(*count))
        .fold(0.0, f32::max);
    Stats {
        white: share(white),
        face: share(face),
        page: share(on_page),
        solid,
        hash,
    }
}

fn judge(before: Option<&Stats>, now: &Stats, after: Option<&Stats>) -> (f32, Option<Rule>) {
    let framed = before.is_some() && after.is_some();
    let relative = |value: f32| if framed { value } else { 0.0 };
    let neighbours = || before.into_iter().chain(after);
    let jump = now.white - neighbours().map(|stats| stats.white).fold(0.0, f32::max);
    let collapse = neighbours()
        .map(|stats| stats.page)
        .reduce(f32::min)
        .map_or(0.0, |floor| floor - now.page);
    let bare = neighbours()
        .map(|stats| stats.page)
        .reduce(f32::max)
        .map_or(0.0, |ceiling| now.page - ceiling);
    let candidates = [
        (now.white, BLANK, Rule::White),
        (relative(bare), JUMP, Rule::Bare),
        (relative(jump), JUMP, Rule::Jump),
        (now.solid, BLANK, Rule::Solid),
        (relative(collapse), COLLAPSE, Rule::Collapse),
    ];
    let score = candidates
        .iter()
        .map(|(value, _, _)| *value)
        .fold(0.0, f32::max);
    let rule = candidates
        .iter()
        .find(|(value, limit, _)| value >= limit)
        .map(|(_, _, rule)| *rule);
    (score, rule)
}

fn copy(frame: &Frame) -> Frame {
    Frame {
        stats: frame.stats,
        size: frame.size,
        pixels: frame.pixels.clone(),
    }
}

fn settle(
    report: &mut Report,
    (index, record): (usize, usize),
    frames: &VecDeque<Frame>,
    at: usize,
    last: bool,
) {
    let now = &frames[at];
    let before = at.checked_sub(1).map(|earlier| &frames[earlier].stats);
    let after = (!last).then(|| &frames[at + 1].stats);
    let (score, rule) = judge(before, &now.stats, after);
    report.worst_white = report.worst_white.max(now.stats.white);
    if score > report.worst_score {
        report.worst_score = score;
        report.worst_index = index;
        report.worst_rule = rule;
        let earlier = at.checked_sub(1).map(|earlier| copy(&frames[earlier]));
        report.worst = Some((copy(now), earlier));
    }
    report.flashes += usize::from(rule.is_some());
    let mostly_white = now.stats.white >= THIRD;
    report.white_frames += usize::from(mostly_white);
    report.bare_frames += usize::from(rule == Some(Rule::Bare));
    report.native_frames += usize::from(now.stats.face >= NATIVE_SHARE);
    let wanted = if rule.is_some() || mostly_white || now.stats.face >= NATIVE_SHARE {
        KEPT_FLASHES
    } else {
        0
    };
    if index < record || report.flagged.len() < wanted {
        report.flagged.push((index, copy(now)));
    }
}

type Mask = Arc<Mutex<Option<RECT>>>;

#[derive(Clone, Copy)]
struct Options {
    page: u32,
    record: usize,
    checked: bool,
    opening: bool,
}

fn run((target, stop, mask): (&AtomicIsize, &AtomicBool, &Mask), options: Options) -> Report {
    let Options {
        page,
        record,
        checked,
        opening,
    } = options;
    let mut report = Report {
        checked,
        ..Report::default()
    };
    let mut recording = Recording::default();
    let mut previous: Vec<u8> = Vec::new();
    let mut window: VecDeque<Frame> = VecDeque::new();
    let mut grab: Option<Grab> = None;
    let mut settled = 0usize;
    let mut first_capture: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let hwnd = HWND(target.load(Ordering::Relaxed) as _);
        let Some((left, top, width, height)) = client_on_screen(hwnd) else {
            std::thread::yield_now();
            continue;
        };
        if grab
            .as_ref()
            .is_none_or(|held| held.size != (width, height))
        {
            grab = Some(Grab::new((width, height)));
        }
        let pixels = grab.as_ref().unwrap().read((left, top));
        report.captures += 1;
        let started = *first_capture.get_or_insert_with(Instant::now);
        if checked {
            CAPTURED.store(report.captures, Ordering::Relaxed);
            if previous != pixels {
                let size = (width, height);
                recording.origin = (left, top);
                let marked = MARKED.load(Ordering::Relaxed);
                recording.push(
                    report.captures,
                    analyse(&pixels, size, page),
                    (&pixels, size),
                    marked,
                );
                previous.clone_from(&pixels);
            }
        }
        let hole = (*mask.lock().unwrap()).map(|area| RECT {
            left: area.left - left,
            top: area.top - top,
            right: area.right - left,
            bottom: area.bottom - top,
        });
        let stats = measure(&pixels, (width, height), page, hole);
        if opening && report.presented_after.is_none() {
            if stats.page < PRESENTED {
                report.unpresented += 1;
                report.unpresented_frame.get_or_insert_with(|| Frame {
                    stats,
                    size: (width, height),
                    pixels: pixels.clone(),
                });
                continue;
            }
            report.presented_after = Some(started.elapsed());
        }
        if window
            .back()
            .is_some_and(|last| last.stats.hash == stats.hash)
        {
            continue;
        }
        report.distinct += 1;
        window.push_back(Frame {
            stats,
            size: (width, height),
            pixels,
        });
        if window.len() == 2 && settled == 0 {
            settle(&mut report, (settled, record), &window, 0, false);
            settled += 1;
        } else if window.len() == WINDOW {
            settle(&mut report, (settled, record), &window, 1, false);
            settled += 1;
            window.pop_front();
        }
    }
    if let Some(last) = window.len().checked_sub(1) {
        settle(&mut report, (settled, record), &window, last, true);
    }
    if checked {
        recording.marks = std::mem::take(&mut *MARKS.lock().unwrap());
        report.segments = segments(&recording);
    }
    report
}

pub struct Sampler {
    stop: Arc<AtomicBool>,
    mask: Mask,
    handle: JoinHandle<Report>,
}

impl Sampler {
    pub fn start(target: Arc<AtomicIsize>, page: u32, record: usize) -> Self {
        Self::begin(
            target,
            Options {
                page,
                record,
                checked: false,
                opening: false,
            },
        )
    }

    pub fn start_opening(target: Arc<AtomicIsize>, page: u32) -> Self {
        Self::begin(
            target,
            Options {
                page,
                record: 1,
                checked: false,
                opening: true,
            },
        )
    }

    pub fn start_checked(target: Arc<AtomicIsize>, page: u32) -> Self {
        MARKS.lock().unwrap().clear();
        MARKED.store(false, Ordering::Relaxed);
        Self::begin(
            target,
            Options {
                page,
                record: 0,
                checked: true,
                opening: false,
            },
        )
    }

    fn begin(target: Arc<AtomicIsize>, options: Options) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let mask = Mask::default();
        let hidden = mask.clone();
        let handle = std::thread::spawn(move || run((&target, &flag, &hidden), options));
        Self { stop, mask, handle }
    }

    pub fn ignore(&self, area: Option<RECT>) {
        *self.mask.lock().unwrap() = area;
    }

    pub fn finish(self) -> Report {
        self.stop.store(true, Ordering::Relaxed);
        self.handle.join().unwrap()
    }
}
