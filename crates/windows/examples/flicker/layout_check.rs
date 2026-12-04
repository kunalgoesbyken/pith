use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::RECT;

const RUN_SHARE: f32 = 0.06;
const RULE_SHARE: f32 = 0.45;
const SIDEBAR_SHARE: f32 = 0.33;
const QUANT: i32 = 6;
const SHEET_WINDOW: Duration = Duration::from_secs(3);
const SHEET_FRAMES: usize = 40;
const TILE_WIDTH: i32 = 330;
const MAX_SMALL: usize = 600;
const PRESS_BLEED: i32 = 4;
const DETAIL_ITEMS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub y: i32,
    pub x0: i32,
    pub x1: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub dividers: Vec<i32>,
    pub runs: Vec<Run>,
}

#[derive(Clone)]
pub struct Small {
    pub size: (i32, i32),
    pub rgba: Vec<u8>,
}

pub struct Seen {
    pub index: usize,
    pub at: Instant,
    pub signature: Signature,
    pub small: Option<Small>,
}

#[derive(Clone, Copy)]
pub struct Mark {
    pub index: usize,
    pub at: Instant,
    pub judged: bool,
    pub press: Option<RECT>,
}

#[derive(Default)]
pub struct Recording {
    pub seen: Vec<Seen>,
    pub marks: Vec<Mark>,
    pub origin: (i32, i32),
    last: Option<Signature>,
    smalls: usize,
}

#[derive(Default, Clone)]
pub struct Segment {
    pub index: usize,
    pub frames: usize,
    pub moved: usize,
    pub gone: usize,
    pub ghosts: usize,
    pub mixed: usize,
    pub first_bad: Option<usize>,
    pub detail: Option<String>,
    pub sheet: Vec<Small>,
}

impl Segment {
    pub fn faults(&self) -> usize {
        self.moved + self.gone + self.ghosts + self.mixed
    }
}

fn colour(pixels: &[u8], at: usize) -> u32 {
    u32::from(pixels[at + 2]) << 16 | u32::from(pixels[at + 1]) << 8 | u32::from(pixels[at])
}

pub fn analyse(pixels: &[u8], size: (i32, i32), page: u32) -> Signature {
    let (width, height) = (size.0 as usize, size.1 as usize);
    let shortest = (RUN_SHARE * width as f32) as usize;
    let rule = (RULE_SHARE * width as f32) as usize;
    let content = (SIDEBAR_SHARE * width as f32) as usize;
    let mut dividers: Vec<i32> = Vec::new();
    let mut runs = Vec::new();
    for row in 0..height {
        let line = row * width;
        let mut column = content;
        while column < width {
            let here = colour(pixels, (line + column) * 4);
            if here == page {
                column += 1;
                continue;
            }
            let start = column;
            while column < width && colour(pixels, (line + column) * 4) == here {
                column += 1;
            }
            let length = column - start;
            if length >= rule {
                if dividers.last().is_none_or(|last| *last + 2 < row as i32) {
                    dividers.push(row as i32);
                }
            } else if length >= shortest {
                runs.push(Run {
                    y: row as i32,
                    x0: start as i32,
                    x1: column as i32,
                });
            }
        }
    }
    Signature { dividers, runs }
}

pub fn shrink(pixels: &[u8], size: (i32, i32)) -> Small {
    let step = (size.0 / TILE_WIDTH).max(1);
    let (width, height) = (size.0 / step, size.1 / step);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        for column in 0..width {
            let at = (((row * step) * size.0 + column * step) * 4) as usize;
            rgba.extend_from_slice(&[pixels[at + 2], pixels[at + 1], pixels[at], u8::MAX]);
        }
    }
    Small {
        size: (width, height),
        rgba,
    }
}

impl Recording {
    pub fn push(
        &mut self,
        index: usize,
        signature: Signature,
        (pixels, size): (&[u8], (i32, i32)),
        marked: bool,
    ) {
        if self.last.as_ref() == Some(&signature) {
            return;
        }
        self.last = Some(signature.clone());
        let small = (marked && self.smalls < MAX_SMALL).then(|| {
            self.smalls += 1;
            shrink(pixels, size)
        });
        self.seen.push(Seen {
            index,
            at: Instant::now(),
            signature,
            small,
        });
    }

    fn current(&self, index: usize) -> Option<&Seen> {
        self.seen.iter().rev().find(|seen| seen.index <= index)
    }
}

fn band(dividers: &[i32], y: i32) -> usize {
    dividers.partition_point(|divider| *divider <= y)
}

type Boxes = BTreeSet<(i32, i32)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Old,
    New,
    Between,
}

fn pressed(run: &Run, press: Option<RECT>) -> bool {
    press.is_some_and(|area| {
        run.y >= area.top - PRESS_BLEED
            && run.y <= area.bottom + PRESS_BLEED
            && run.x0 >= area.left - PRESS_BLEED
            && run.x1 <= area.right + PRESS_BLEED
    })
}

fn rows(signature: &Signature, bands: &[i32], press: Option<RECT>) -> Vec<Boxes> {
    let mut found = vec![Boxes::new(); bands.len() + 1];
    for run in signature.runs.iter().filter(|run| !pressed(run, press)) {
        found[band(bands, run.y)].insert((run.x0 / QUANT, run.x1 / QUANT));
    }
    found
}

fn render(boxes: &Boxes) -> String {
    boxes
        .iter()
        .take(DETAIL_ITEMS)
        .map(|(from, to)| format!("{}-{}", from * QUANT, to * QUANT))
        .collect::<Vec<_>>()
        .join(",")
}

struct Verdict {
    moved: bool,
    gone: bool,
    ghost: bool,
    mixed: bool,
    note: String,
}

fn verdict(
    frame: &Signature,
    (before, after): (&Signature, &Signature),
    (bands, press): (&[i32], Option<RECT>),
) -> Verdict {
    let mut verdict = Verdict {
        moved: frame.dividers != before.dividers && frame.dividers != after.dividers,
        gone: false,
        ghost: false,
        mixed: false,
        note: String::new(),
    };
    let (was, will, now) = (
        rows(before, bands, press),
        rows(after, bands, press),
        rows(frame, bands, press),
    );
    let mut phases = Vec::new();
    for (index, ((was, will), now)) in was.iter().zip(&will).zip(&now).enumerate() {
        let kept: Boxes = was.intersection(will).copied().collect();
        let missing: Boxes = kept.difference(now).copied().collect();
        let steady = was == will;
        let extra = steady && now != was && now.difference(was).next().is_some();
        if !missing.is_empty() {
            verdict.gone = true;
            verdict
                .note
                .push_str(&format!(" row {index} missing [{}]", render(&missing)));
        }
        if extra {
            verdict.ghost = true;
            let added: Boxes = now.difference(was).copied().collect();
            verdict
                .note
                .push_str(&format!(" row {index} extra [{}]", render(&added)));
        }
        if !steady {
            phases.push(if now == was {
                Phase::Old
            } else if now == will {
                Phase::New
            } else {
                Phase::Between
            });
        }
    }
    verdict.mixed = phases.contains(&Phase::Old) && phases.iter().any(|phase| *phase != Phase::Old);
    if verdict.mixed {
        verdict.note.push_str(" rows changed at different moments");
    }
    verdict
}

fn judge(
    segment: &mut Segment,
    frame: &Seen,
    known: (&Signature, &Signature),
    context: (&[i32], Option<RECT>),
) {
    segment.frames += 1;
    let verdict = verdict(&frame.signature, known, context);
    segment.moved += usize::from(verdict.moved);
    segment.gone += usize::from(verdict.gone);
    segment.ghosts += usize::from(verdict.ghost);
    segment.mixed += usize::from(verdict.mixed);
    let bad = verdict.moved || verdict.gone || verdict.ghost || verdict.mixed;
    if bad && segment.first_bad.is_none() {
        segment.first_bad = Some(frame.index);
        segment.detail = Some(format!(
            "frame {} dividers {:?} before {:?} after {:?}{}",
            frame.index, frame.signature.dividers, known.0.dividers, known.1.dividers, verdict.note
        ));
    }
}

pub fn segments(recording: &Recording) -> Vec<Segment> {
    let mut found = Vec::new();
    for (index, pair) in recording.marks.windows(2).enumerate() {
        let (start, end) = (pair[0], pair[1]);
        if !end.judged {
            continue;
        }
        let (Some(before), Some(after)) =
            (recording.current(start.index), recording.current(end.index))
        else {
            continue;
        };
        let mut segment = Segment {
            index,
            ..Segment::default()
        };
        let bands = before.signature.dividers.clone();
        let press = start.press.map(|area| RECT {
            left: area.left - recording.origin.0,
            top: area.top - recording.origin.1,
            right: area.right - recording.origin.0,
            bottom: area.bottom - recording.origin.1,
        });
        for frame in recording
            .seen
            .iter()
            .filter(|seen| seen.index > start.index && seen.index <= end.index)
        {
            judge(
                &mut segment,
                frame,
                (&before.signature, &after.signature),
                (&bands, press),
            );
        }
        let tiles = std::iter::once(before)
            .chain(recording.seen.iter().filter(|seen| {
                seen.index > start.index
                    && seen.index <= end.index
                    && seen.at.duration_since(start.at) < SHEET_WINDOW
            }))
            .filter_map(|seen| seen.small.clone())
            .take(SHEET_FRAMES);
        segment.sheet = tiles.collect();
        found.push(segment);
    }
    found
}

pub fn sheet(tiles: &[Small]) -> Option<((u32, u32), Vec<u8>)> {
    const COLUMNS: usize = 5;
    const GAP: i32 = 6;
    let first = tiles.first()?;
    let (tile_width, tile_height) = first.size;
    let rows = tiles.len().div_ceil(COLUMNS) as i32;
    let width = COLUMNS as i32 * (tile_width + GAP) + GAP;
    let height = rows * (tile_height + GAP) + GAP;
    let mut rgba = vec![0x80u8; (width * height * 4) as usize];
    for (index, tile) in tiles.iter().enumerate() {
        let left = GAP + (index % COLUMNS) as i32 * (tile_width + GAP);
        let top = GAP + (index / COLUMNS) as i32 * (tile_height + GAP);
        for row in 0..tile.size.1.min(tile_height) {
            let from = (row * tile.size.0 * 4) as usize;
            let to = (((top + row) * width + left) * 4) as usize;
            let span = (tile.size.0.min(tile_width) * 4) as usize;
            rgba[to..to + span].copy_from_slice(&tile.rgba[from..from + span]);
        }
    }
    Some(((width as u32, height as u32), rgba))
}
