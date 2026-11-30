use crate::{CHANNEL_MAX, Rgb};

pub const INK: Rgb = Rgb(0x1C1814);
pub const CREAM: Rgb = Rgb(0xF7F1E5);
pub const ORANGE: Rgb = Rgb(0xDD6528);
pub const PAUSED_GREY: Rgb = Rgb(0x8C8680);
const SAMPLES: u32 = 8;

type Corner = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl Disc {
    fn contains(&self, (px, py): Corner) -> bool {
        (px - self.x).hypot(py - self.y) <= self.radius
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    pub grid: f32,
    pub disc: Disc,
    pub left: [Corner; 4],
    pub right: [Corner; 4],
}

const fn halves(grid: f32, gap: (f32, f32)) -> ([Corner; 4], [Corner; 4]) {
    (
        [(0.0, 0.0), (gap.0, 0.0), (gap.0, grid), (0.0, grid)],
        [(gap.1, 0.0), (grid, 0.0), (grid, grid), (gap.1, grid)],
    )
}

pub const CUT: Drawing = Drawing {
    grid: 64.0,
    disc: Disc {
        x: 32.0,
        y: 32.0,
        radius: 26.0,
    },
    left: [(0.0, 0.0), (31.0, 0.0), (25.0, 64.0), (0.0, 64.0)],
    right: [(35.0, 0.0), (64.0, 0.0), (64.0, 64.0), (29.0, 64.0)],
};

pub const CUT_24: Drawing = {
    let (left, right) = halves(24.0, (11.0, 12.0));
    Drawing {
        grid: 24.0,
        disc: Disc {
            x: 12.0,
            y: 12.0,
            radius: 11.0,
        },
        left,
        right,
    }
};

pub const CUT_16: Drawing = {
    let (left, right) = halves(16.0, (7.0, 8.0));
    Drawing {
        grid: 16.0,
        disc: Disc {
            x: 8.0,
            y: 8.0,
            radius: 7.0,
        },
        left,
        right,
    }
};

const HINTED_UP_TO: [(u32, &Drawing); 2] = [(20, &CUT_16), (27, &CUT_24)];

pub fn drawing(size: u32) -> &'static Drawing {
    HINTED_UP_TO
        .iter()
        .find(|(limit, _)| size <= *limit)
        .map_or(&CUT, |(_, drawing)| drawing)
}

fn inside(polygon: &[Corner; 4], (px, py): Corner) -> bool {
    let turns = polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .map(|(a, b)| (b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0));
    let (mut positive, mut negative) = (false, false);
    for turn in turns {
        positive |= turn > 0.0;
        negative |= turn < 0.0;
    }
    !(positive && negative)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub left: Rgb,
    pub right: Rgb,
}

impl Look {
    pub const fn new(left: Rgb, right: Rgb) -> Self {
        Self { left, right }
    }

    pub const fn single(color: Rgb) -> Self {
        Self::new(color, color)
    }

    pub const ON_LIGHT: Self = Self::new(INK, ORANGE);
    pub const ON_DARK: Self = Self::new(CREAM, ORANGE);

    fn shade(&self, drawing: &Drawing, point: Corner) -> Option<Rgb> {
        if !drawing.disc.contains(point) {
            return None;
        }
        if inside(&drawing.left, point) {
            return Some(self.left);
        }
        inside(&drawing.right, point).then_some(self.right)
    }
}

fn coverage(look: &Look, drawing: &Drawing, size: u32, (column, row): (u32, u32)) -> [u8; 4] {
    let to_grid = drawing.grid / size as f32;
    let mut total = [0.0f32; 4];
    for sample_y in 0..SAMPLES {
        for sample_x in 0..SAMPLES {
            let point = (
                (column as f32 + (sample_x as f32 + 0.5) / SAMPLES as f32) * to_grid,
                (row as f32 + (sample_y as f32 + 0.5) / SAMPLES as f32) * to_grid,
            );
            if let Some(color) = look.shade(drawing, point) {
                let [r, g, b] = color.unit_channels();
                for (sum, value) in total.iter_mut().zip([r, g, b, 1.0]) {
                    *sum += value;
                }
            }
        }
    }
    let [r, g, b, a] = total.map(|sum| sum / (SAMPLES * SAMPLES) as f32);
    if a <= 0.0 {
        return [0; 4];
    }
    [r / a, g / a, b / a, a].map(|channel| (channel * CHANNEL_MAX as f32).round() as u8)
}

pub fn render_mark(size: u32, look: &Look) -> Vec<u8> {
    let drawing = drawing(size);
    (0..size)
        .flat_map(|row| (0..size).map(move |column| (column, row)))
        .flat_map(|cell| coverage(look, drawing, size, cell))
        .collect()
}
