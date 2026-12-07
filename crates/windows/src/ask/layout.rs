use windows::Win32::Foundation::RECT;

use crate::ui::{BUTTON_HEIGHT, Role, S1, S2, S3, S5, Scale, Tone, button_width, rect};

pub const OPEN_LABEL: &str = "Open";
pub const COPY_LABEL: &str = "Copy";
pub const HINT: &str = "Ask about what is on this screen";
pub const FOOTER: &str = "Answered on this PC. Nothing was sent.";

const WIDTH: i32 = 560;
const MARGIN: i32 = S5;
const FIELD_HEIGHT: i32 = 40;
const EDIT_INSET: i32 = S3;
const EDIT_HEIGHT: i32 = 20;
const EXCERPT_LINES: i32 = 3;
pub const LINE_SLACK: i32 = 4;
const ROW_GAP: i32 = S3;

#[derive(Clone, Debug, PartialEq)]
pub struct RowLayout {
    pub block: RECT,
    pub label: RECT,
    pub excerpt: RECT,
    pub open: RECT,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub client: RECT,
    pub field: RECT,
    pub edit: RECT,
    pub status: RECT,
    pub rows: Vec<RowLayout>,
    pub footer: RECT,
    pub copy: RECT,
}

pub fn row_height(scale: Scale) -> i32 {
    let px = |logical| scale.px(logical);
    px(Role::BodyStrong.line()) + px(S1) + px(EXCERPT_LINES * Role::Caption.line()) + px(ROW_GAP)
}

pub fn build(scale: Scale, rows: usize) -> Layout {
    let px = |logical| scale.px(logical);
    let left = px(MARGIN);
    let inner = px(WIDTH) - 2 * left;
    let field = rect(left, px(MARGIN), inner, px(FIELD_HEIGHT));
    let edit_height = px(EDIT_HEIGHT);
    let edit = rect(
        field.left + px(EDIT_INSET),
        field.top + (px(FIELD_HEIGHT) - edit_height) / 2,
        inner - 2 * px(EDIT_INSET),
        edit_height,
    );
    let status = rect(left, field.bottom + px(S2), inner, px(Role::Caption.line()));
    let top = status.bottom + px(S3);
    let open_width = button_width(scale, OPEN_LABEL, Tone::Standard);
    let text_width = inner - open_width - px(S3);
    let rows: Vec<RowLayout> = (0..rows)
        .map(|index| {
            let y = top + index as i32 * row_height(scale);
            let label = rect(left, y, text_width, px(Role::BodyStrong.line()));
            let excerpt = rect(
                left,
                label.bottom + px(S1),
                text_width,
                px(EXCERPT_LINES * Role::Caption.line()),
            );
            RowLayout {
                block: rect(left, y, text_width, excerpt.bottom - y),
                label,
                excerpt,
                open: rect(left + inner - open_width, y, open_width, px(BUTTON_HEIGHT)),
            }
        })
        .collect();
    let footer_top = top + rows.len() as i32 * row_height(scale);
    let copy_width = button_width(scale, COPY_LABEL, Tone::Standard);
    let footer = rect(
        left,
        footer_top,
        inner - copy_width - px(S3),
        px(BUTTON_HEIGHT),
    );
    let copy = rect(
        left + inner - copy_width,
        footer_top,
        copy_width,
        px(BUTTON_HEIGHT),
    );
    Layout {
        client: rect(0, 0, px(WIDTH), footer.bottom + px(MARGIN)),
        field,
        edit,
        status,
        rows,
        footer,
        copy,
    }
}
