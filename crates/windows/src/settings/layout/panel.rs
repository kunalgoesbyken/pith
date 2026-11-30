use pith_core::HISTORY_DAYS;
use windows::Win32::Foundation::RECT;

use super::grid::{BAR_GAP, BAR_MIN, PLOT_HEIGHT, STRIP_GAP};
use crate::ui::{Role, Scale, height, rect, width};

#[derive(Clone, Copy, Debug)]
pub struct TileRects {
    pub number: RECT,
    pub caption: RECT,
}

#[derive(Clone, Debug)]
pub struct StripRects {
    pub caption: RECT,
    pub axis: RECT,
    pub bars: Vec<RECT>,
}

pub fn tile_rects(scale: Scale, local: RECT) -> TileRects {
    let number = rect(
        local.left,
        local.top,
        width(local),
        scale.px(Role::Title.line()),
    );
    let caption = rect(
        local.left,
        number.bottom,
        width(local),
        scale.px(Role::Caption.line()),
    );
    TileRects { number, caption }
}

pub fn strip_rects(scale: Scale, local: RECT, days: &[u64; HISTORY_DAYS]) -> StripRects {
    let line = scale.px(Role::Caption.line());
    let gap = scale.px(STRIP_GAP);
    let caption = rect(local.left, local.top, width(local), line);
    let plot = rect(
        local.left,
        caption.bottom + gap,
        width(local),
        scale.px(PLOT_HEIGHT),
    );
    let axis = rect(local.left, local.bottom - line, width(local), line);
    let bar_gap = scale.px(BAR_GAP);
    let each = (width(plot) - bar_gap * (HISTORY_DAYS as i32 - 1)) / HISTORY_DAYS as i32;
    let peak = days.iter().copied().max().unwrap_or(0).max(1);
    let bars = days
        .iter()
        .enumerate()
        .map(|(index, words)| {
            let tall = (height(plot) as u64 * words / peak) as i32;
            let bar_height = tall.max(scale.px(BAR_MIN));
            let left = plot.left + index as i32 * (each + bar_gap);
            rect(left, plot.bottom - bar_height, each, bar_height)
        })
        .collect();
    StripRects {
        caption,
        axis,
        bars,
    }
}
