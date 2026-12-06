mod builder;
mod grid;
mod item;
mod panel;
mod row;
mod sidebar;
mod thumb;

use windows::Win32::Foundation::RECT;

use super::model::Model;
use super::pages;
use crate::ui::{Rgb, Scale};

pub use builder::{SEPARATOR, Sheet, Start};
pub use grid::{DEFAULT_CLIENT, MIN_CLIENT};
pub use item::{Class, Face, Field, Item};
pub use row::{Meter, PlacedRow, PlacedSample, Row, Sample, Voice};

use row::union;

use grid::{COLUMN_MAX, PANE_BOTTOM, PANE_PAD, PANE_TOP, SIDEBAR_WIDTH};
pub use panel::{strip_rects, tile_rects};
pub use thumb::{Bar, Grip, Hit};

pub const NAV_ID: i32 = 100;
pub const FIELD_ID: i32 = 160;
pub const PAGE_ID: i32 = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: i32,
    pub bounds: RECT,
    pub item: Item,
    pub backdrop: Rgb,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Title(RECT, String),
    Heading(RECT, String),
    Lead(RECT, String),
    Note(RECT, String, Voice),
    Card(RECT),
    Rule(RECT),
    List(Vec<PlacedRow>),
    Keys(RECT, Vec<(Vec<String>, String)>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub sidebar: RECT,
    pub brand: RECT,
    pub wordmark: (RECT, String),
    pub group: (RECT, String),
    pub group_rule: RECT,
    pub version: (RECT, String),
    pub blocks: Vec<Block>,
    pub controls: Vec<Placed>,
    pub content_height: i32,
    pub thumb: Option<RECT>,
}

impl Layout {
    fn same_frame(&self, next: &Self) -> bool {
        self.sidebar == next.sidebar
            && self.brand == next.brand
            && self.wordmark == next.wordmark
            && self.group == next.group
            && self.group_rule == next.group_rule
            && self.version == next.version
            && self.content_height == next.content_height
            && self.thumb == next.thumb
            && self.blocks.len() == next.blocks.len()
    }

    pub fn repaint_area(&self, next: &Self) -> Option<RECT> {
        if !self.same_frame(next) {
            return None;
        }
        let mut area = None;
        for (old, new) in self.blocks.iter().zip(&next.blocks) {
            if old == new {
                continue;
            }
            let (Block::List(old), Block::List(new)) = (old, new) else {
                return None;
            };
            if old.len() != new.len() {
                return None;
            }
            for (before, after) in old.iter().zip(new) {
                if let Some(changed) = before.text_change(after)? {
                    area = Some(union(area, changed));
                }
            }
        }
        match (area, self.control_damage(next)) {
            (Some(text), Some(controls)) => Some(union(Some(text), controls)),
            (text, controls) => text.or(controls),
        }
    }

    fn control_damage(&self, next: &Self) -> Option<RECT> {
        let gone = self
            .controls
            .iter()
            .filter(|placed| next.control(placed.id) != Some(*placed))
            .map(|placed| placed.bounds);
        let arrived = next
            .controls
            .iter()
            .filter(|placed| self.control(placed.id) != Some(*placed))
            .map(|placed| placed.bounds);
        gone.chain(arrived)
            .fold(None, |area, bounds| Some(union(area, bounds)))
    }

    pub fn control(&self, id: i32) -> Option<&Placed> {
        self.controls.iter().find(|placed| placed.id == id)
    }
}

fn pane_size(scale: Scale, client_width: i32) -> (i32, i32) {
    let left = scale.px(SIDEBAR_WIDTH) + scale.px(PANE_PAD);
    let width = client_width.max(scale.px(MIN_CLIENT.0));
    let span = (width - left - scale.px(PANE_PAD)).clamp(0, scale.px(COLUMN_MAX));
    (left, span)
}

pub fn build(model: &Model) -> Layout {
    let scale = model.scale;
    let viewport = model.viewport;
    let palette = &model.theme.palette;
    let (left, span) = pane_size(scale, viewport.0);
    let mut sheet = Sheet::new(
        scale,
        palette.page,
        (left, span),
        Start {
            top: scale.px(PANE_TOP) - model.scroll,
            first_id: PAGE_ID,
        },
    );
    pages::build(model, &mut sheet);
    let built = sheet.finish();
    let content_height = built.bottom + model.scroll + scale.px(PANE_BOTTOM);
    let side = sidebar::build(model);
    let controls = side.controls.into_iter().chain(built.controls).collect();
    Layout {
        sidebar: side.bounds,
        brand: side.brand,
        wordmark: side.wordmark,
        group: side.group,
        group_rule: side.rule,
        version: side.version,
        blocks: built.blocks,
        controls,
        content_height,
        thumb: Bar::new(scale, viewport, content_height).map(|bar| bar.thumb(model.scroll)),
    }
}
