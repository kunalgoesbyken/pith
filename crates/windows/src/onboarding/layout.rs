use pith_core::{Key, Keymap};
use windows::Win32::Foundation::RECT;

use super::model::Model;
use crate::ui::{
    BUTTON_HEIGHT, KeyHint, Role, S1, S2, S3, S4, S6, S7, STROKE, TOGGLE_HEIGHT, Text, expand,
    key_columns_height, measure, rect, toggle_width,
};

pub const TITLE: &str = "Welcome to Pith";
pub const TRY_LABEL: &str = "Try it";
pub const TRAY_NOTE: &str = "Pith lives in the tray. Windows may hide it under the arrow.";
pub const HINT: &str = "Click at the end of the sentence and pause for a second. The rest appears in grey. Then press the keys above.";
pub const KEYS_NOTE: &str = "With no suggestion showing, Tab is a normal Tab.";
pub const USE_FILE_LABEL: &str = "Use a model file";
pub const START_LABEL: &str = "Start Pith when I sign in";
pub const CLASH_NOTE: &str = "If another tool also suggests on Tab, turn it off:\nWord and Outlook: File > Options\nGmail: Settings > Smart Compose\nWindows: Settings > Time & language > Typing";

pub fn uses_tab(keymap: &Keymap) -> bool {
    keymap
        .accept_all
        .iter()
        .chain(&keymap.accept_word)
        .any(|chord| chord.key == Key::Tab)
}

pub fn keys_name(hints: &[KeyHint], tab: bool) -> String {
    let sentences: Vec<String> = hints
        .iter()
        .map(|hint| format!("{} {}.", hint.chords.join(" or "), hint.caption(false)))
        .collect();
    let sentences = sentences.join(" ");
    if tab {
        format!("{sentences} {KEYS_NOTE}")
    } else {
        sentences
    }
}

const WIDTH: i32 = 560;
const MARGIN: i32 = S6;
const MARK: i32 = S6;
const BAR: i32 = S1;
const SECTION_GAP: i32 = S4;
const STATUS_PAD: i32 = S3;
const STATUS_MIN: i32 = S7 + S3;
const EDIT_HEIGHT: i32 = S7 + S4;
const EDIT_INSET_TOP: i32 = S3;
const EDIT_INSET_BOTTOM: i32 = S2;
const FOOTER: i32 = S6 + S4;
pub const DONE_WIDTH: i32 = 96;
const USE_FILE_WIDTH: i32 = 168;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub client: RECT,
    pub mark: RECT,
    pub title: RECT,
    pub promise: RECT,
    pub rule_promise: RECT,
    pub status: RECT,
    pub progress: RECT,
    pub rule_status: RECT,
    pub use_file: RECT,
    pub keys: RECT,
    pub note: RECT,
    pub rule_keys: RECT,
    pub try_label: RECT,
    pub hint: RECT,
    pub field: RECT,
    pub practice: RECT,
    pub clash: RECT,
    pub start: RECT,
    pub start_label: RECT,
    pub rule_footer: RECT,
    pub tray_note: RECT,
    pub done: RECT,
}

pub struct StatusText {
    pub headline: RECT,
    pub detail: Option<RECT>,
}

fn headline_height(model: &Model, width: i32) -> i32 {
    if !model.step.is_failed() {
        return model.scale.px(Role::BodyStrong.line());
    }
    let style = Text::new(Role::BodyStrong, model.theme.palette.text).wrapping();
    measure(model.scale, &model.step.status(), style, width).1
}

pub fn status_text(model: &Model, local: RECT) -> StatusText {
    let width = local.right - local.left;
    let line = model.scale.px(Role::Caption.line());
    StatusText {
        headline: rect(local.left, local.top, width, headline_height(model, width)),
        detail: model
            .step
            .detail()
            .map(|_| rect(local.left, local.bottom - line, width, line)),
    }
}

fn wrapped(model: &Model, text: &str, width: i32) -> i32 {
    let style = Text::new(Role::Caption, model.theme.palette.text_secondary).wrapping();
    measure(model.scale, text, style, width).1
}

pub fn build(model: &Model) -> Layout {
    let scale = model.scale;
    let px = |logical| scale.px(logical);
    let stroke = px(STROKE);
    let left = px(MARGIN);
    let inner = px(WIDTH) - 2 * left;
    let mut y = px(MARGIN) - model.scroll;
    let heading = px(Role::Title.line()).max(px(MARK));
    let mark = rect(left, y + (heading - px(MARK)) / 2, px(MARK), px(MARK));
    let title_left = mark.right + px(S3);
    let title = rect(
        title_left,
        y + (heading - px(Role::Title.line())) / 2,
        left + inner - title_left,
        px(Role::Title.line()),
    );
    y += heading + px(S2);
    let (_, promise_height) = measure(
        scale,
        &model.promise,
        Text::new(Role::Body, model.theme.palette.text_secondary).wrapping(),
        inner,
    );
    let promise = rect(left, y, inner, promise_height);
    y = promise.bottom + px(SECTION_GAP);
    let rule_promise = rect(left, y, inner, stroke);
    y = rule_promise.bottom;

    let headline_height = headline_height(model, inner);
    let bar = model.step.permille().is_some();
    let bar_extra = if bar { px(S2 + BAR + S2) } else { 0 };
    let detail = if model.step.detail().is_some() {
        px(Role::Caption.line())
    } else {
        0
    };
    let content = headline_height + bar_extra + detail;
    let block = (2 * px(STATUS_PAD) + content).max(px(STATUS_MIN));
    let status = rect(left, y + (block - content) / 2, inner, content);
    let progress = rect(
        left,
        status.top + headline_height + px(S2),
        inner,
        if bar { px(BAR) } else { 0 },
    );
    y += block;
    let rule_status = rect(left, y, inner, stroke);
    y = rule_status.bottom + px(SECTION_GAP);

    let keys = rect(left, y, inner, key_columns_height(scale));
    y = keys.bottom;
    let note = if model.tab {
        rect(left, y + px(S4), inner, px(Role::Caption.line()))
    } else {
        rect(left, y, inner, 0)
    };
    y = note.bottom + px(SECTION_GAP);
    let rule_keys = rect(left, y, inner, stroke);
    y = rule_keys.bottom + px(SECTION_GAP);

    let try_label = rect(left, y, inner, px(Role::BodyStrong.line()));
    let hint = rect(left, try_label.bottom, inner, wrapped(model, HINT, inner));
    let field = rect(left, hint.bottom + px(S2), inner, px(EDIT_HEIGHT));
    let pad = px(S3);
    let practice = rect(
        field.left + pad,
        field.top + px(EDIT_INSET_TOP),
        inner - 2 * pad,
        px(EDIT_HEIGHT - EDIT_INSET_TOP - EDIT_INSET_BOTTOM),
    );
    y = field.bottom;
    let clash = if model.tab {
        rect(left, y + px(S4), inner, wrapped(model, CLASH_NOTE, inner))
    } else {
        rect(left, y, inner, 0)
    };
    y = clash.bottom + px(SECTION_GAP);

    let offered = model.start_offered && model.step.practice_enabled();
    let (start, start_label) = if offered {
        let toggle_height = px(TOGGLE_HEIGHT);
        let line = px(Role::Body.line());
        let row = toggle_height.max(line);
        let visual = rect(
            left,
            y + (row - toggle_height) / 2,
            toggle_width(scale),
            toggle_height,
        );
        let label_left = visual.right + px(S3);
        let label = rect(
            label_left,
            y + (row - line) / 2,
            left + inner - label_left,
            line,
        );
        y += row + px(SECTION_GAP);
        (expand(visual, scale), label)
    } else {
        (rect(left, y, 0, 0), rect(left, y, 0, 0))
    };

    let rule_footer = rect(0, y, px(WIDTH), stroke);
    let footer = rect(0, rule_footer.bottom, px(WIDTH), px(FOOTER));
    let button_height = px(BUTTON_HEIGHT);
    let done = expand(
        rect(
            left + inner - px(DONE_WIDTH),
            footer.top + (px(FOOTER) - button_height) / 2,
            px(DONE_WIDTH),
            button_height,
        ),
        scale,
    );
    let use_file = if model.step.offers_file() {
        expand(
            rect(
                left,
                footer.top + (px(FOOTER) - button_height) / 2,
                px(USE_FILE_WIDTH),
                button_height,
            ),
            scale,
        )
    } else {
        rect(left, footer.top, 0, 0)
    };
    let tray_note = rect(
        left,
        footer.top,
        inner - px(DONE_WIDTH) - px(S4),
        px(FOOTER),
    );
    Layout {
        client: rect(0, 0, px(WIDTH), footer.bottom + model.scroll),
        mark,
        title,
        promise,
        rule_promise,
        status,
        progress,
        rule_status,
        use_file,
        keys,
        note,
        rule_keys,
        try_label,
        hint,
        field,
        practice,
        clash,
        start,
        start_label,
        rule_footer,
        tray_note,
        done,
    }
}
