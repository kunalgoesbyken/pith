use std::collections::BTreeSet;
use std::time::{Duration, Instant};

const RUN_SHARE: f32 = 0.06;
const RULE_SHARE: f32 = 0.45;
const SIDEBAR_SHARE: f32 = 0.33;
const QUANT: i32 = 6;
const SHEET_WINDOW: Duration = Duration::from_secs(3);
const SHEET_FRAMES: usize = 40;
const TILE_WIDTH: i32 = 330;
const MAX_SMALL: usize = 600;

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

#[derive(Default)]
pub struct Recording {
    pub seen: Vec<Seen>,
    pub marks: Vec<(usize, Instant)>,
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

fn boxes(signature: &Signature, bands: &[i32]) -> BTreeSet<(usize, i32, i32)> {
    signature
        .runs
        .iter()
        .map(|run| (band(bands, run.y), run.x0 / QUANT, run.x1 / QUANT))
        .collect()
}

fn judge(segment: &mut Segment, frame: &Seen, known: (&Signature, &Signature), bands: &[i32]) {
    segment.frames += 1;
    let (before, after) = known;
    let mut bad = false;
    if frame.signature.dividers != before.dividers && frame.signature.dividers != after.dividers {
        segment.moved += 1;
        bad = true;
    }
    let (was, will, now) = (
        boxes(before, bands),
        boxes(after, bands),
        boxes(&frame.signature, bands),
    );
    if now != was && now != will {
        let kept: BTreeSet<_> = was.intersection(&will).copied().collect();
        let allowed: BTreeSet<_> = was.union(&will).copied().collect();
        if kept.iter().any(|item| !now.contains(item)) {
            segment.gone += 1;
        } else if now.iter().any(|item| !allowed.contains(item)) {
            segment.ghosts += 1;
        } else {
            segment.mixed += 1;
        }
        bad = true;
    }
    if bad && segment.first_bad.is_none() {
        segment.first_bad = Some(frame.index);
    }
}

pub fn segments(recording: &Recording) -> Vec<Segment> {
    let mut found = Vec::new();
    for (index, pair) in recording.marks.windows(2).enumerate() {
        let ((from, began), (to, _)) = (pair[0], pair[1]);
        let (Some(before), Some(after)) = (recording.current(from), recording.current(to)) else {
            continue;
        };
        let mut segment = Segment {
            index,
            ..Segment::default()
        };
        let bands = before.signature.dividers.clone();
        for frame in recording
            .seen
            .iter()
            .filter(|seen| seen.index > from && seen.index <= to)
        {
            judge(
                &mut segment,
                frame,
                (&before.signature, &after.signature),
                &bands,
            );
        }
        let tiles = std::iter::once(before)
            .chain(recording.seen.iter().filter(|seen| {
                seen.index > from
                    && seen.index <= to
                    && seen.at.duration_since(began) < SHEET_WINDOW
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
