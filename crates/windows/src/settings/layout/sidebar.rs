use windows::Win32::Foundation::RECT;

use super::grid::{
    BRAND_GAP, BRAND_MARK, GROUP_LABEL_BOTTOM, GROUP_LABEL_TOP, GROUP_RULE_GAP, GROUP_RULE_INSET,
    NAV_HEIGHT, SIDEBAR_BOTTOM, SIDEBAR_INSET, SIDEBAR_TOP, SIDEBAR_WIDTH, WORDMARK_GAP,
};
use super::{NAV_ID, Placed};
use crate::settings::layout::Item;
use crate::settings::model::Model;
use crate::settings::page::Page;
use crate::ui::{FOCUS_MARGIN, NAV_PAD, Role, STROKE, expand, rect};

const GROUP_LABEL: &str = "Settings";
const WORDMARK: &str = "Pith";

pub struct Sidebar {
    pub bounds: RECT,
    pub brand: RECT,
    pub wordmark: (RECT, String),
    pub group: (RECT, String),
    pub rule: RECT,
    pub version: (RECT, String),
    pub controls: Vec<Placed>,
}

pub fn build(model: &Model) -> Sidebar {
    let scale = model.scale;
    let width = scale.px(SIDEBAR_WIDTH);
    let inset = scale.px(SIDEBAR_INSET);
    let top = scale.px(SIDEBAR_TOP);
    let text_left = inset + scale.px(NAV_PAD);
    let row = scale.px(Role::Wordmark.line()).max(scale.px(BRAND_MARK));
    let mark = scale.px(BRAND_MARK);
    let brand = rect(text_left, top + (row - mark) / 2, mark, mark);
    let word_left = brand.right + scale.px(WORDMARK_GAP);
    let wordmark = rect(
        word_left,
        top + (row - scale.px(Role::Wordmark.line())) / 2,
        width - inset - word_left,
        scale.px(Role::Wordmark.line()),
    );
    let nav_gap = 2 * scale.px(FOCUS_MARGIN);
    let stride = scale.px(NAV_HEIGHT) + nav_gap;
    let backdrop = model.theme.palette.base;
    let mut y = top + row + scale.px(BRAND_GAP);
    let mut rule = RECT::default();
    let mut group = (RECT::default(), GROUP_LABEL.to_string());
    let mut controls = Vec::new();
    for (index, page) in Page::ALL.into_iter().enumerate() {
        controls.push(Placed {
            id: NAV_ID + index as i32,
            bounds: expand(
                rect(inset, y, width - 2 * inset, scale.px(NAV_HEIGHT)),
                scale,
            ),
            item: Item::nav(page, index == 0, page == model.page),
            backdrop,
        });
        y += stride;
        if index == 0 {
            y += scale.px(GROUP_RULE_GAP) - nav_gap;
            let rule_inset = scale.px(GROUP_RULE_INSET);
            rule = rect(rule_inset, y, width - 2 * rule_inset, scale.px(STROKE));
            y = rule.bottom + scale.px(GROUP_LABEL_TOP);
            let line = scale.px(Role::Caption.line());
            group.0 = rect(text_left, y, width - text_left - inset, line);
            y = group.0.bottom + scale.px(GROUP_LABEL_BOTTOM);
        }
    }
    let line = scale.px(Role::Caption.line());
    let version = rect(
        text_left,
        model.viewport.1 - scale.px(SIDEBAR_BOTTOM) - line,
        width - text_left - inset,
        line,
    );
    Sidebar {
        bounds: rect(0, 0, width, model.viewport.1),
        brand,
        wordmark: (wordmark, WORDMARK.to_string()),
        group,
        rule,
        version: (version, format!("Pith {}", env!("CARGO_PKG_VERSION"))),
        controls,
    }
}
