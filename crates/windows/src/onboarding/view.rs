use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Controls::{BST_CHECKED, DRAWITEMSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::{BM_GETCHECK, SendMessageW};

use super::layout::{
    CLASH_NOTE, HINT, KEYS_NOTE, Layout, START_LABEL, TITLE, TRAY_NOTE, TRY_LABEL, USE_FILE_LABEL,
    status_text,
};
use super::model::Model;
use super::{DONE_ID, HINT_ID, KEYS_ID, PROGRESS_ID, START_ID, STATUS_ID, USE_FILE_ID};
use crate::ui::{
    self, Canvas, Corner, KeyColumn, Look, Role, Text, Tone, paint_backdrop, paint_key_columns,
    paint_mark, width,
};

fn rule(canvas: &Canvas, model: &Model, bounds: RECT) {
    canvas.fill(bounds, model.theme.palette.divider);
}

pub fn paint_page(canvas: &Canvas, model: &Model, layout: &Layout, focused: bool) {
    let palette = &model.theme.palette;
    let quiet = Text::new(Role::Caption, palette.text_secondary);
    canvas.clear(palette.page);
    paint_mark(canvas, layout.mark, &model.theme);
    canvas.text(layout.title, TITLE, Text::new(Role::Title, palette.text));
    canvas.text(
        layout.promise,
        &model.promise,
        Text::new(Role::Body, palette.text_secondary).wrapping(),
    );
    for bounds in [layout.rule_promise, layout.rule_status, layout.rule_keys] {
        rule(canvas, model, bounds);
    }
    if model.tab {
        canvas.text(layout.note, KEYS_NOTE, quiet);
        canvas.text(layout.clash, CLASH_NOTE, quiet.wrapping());
    }
    if model.step.practice_enabled() {
        canvas.text(
            layout.try_label,
            TRY_LABEL,
            Text::new(Role::BodyStrong, palette.text),
        );
        ui::field::paint_frame(canvas, &model.theme, model.scale, layout.field, focused);
        if model.start_offered {
            canvas.text(
                layout.start_label,
                START_LABEL,
                Text::new(Role::Body, palette.text),
            );
        }
    }
    rule(canvas, model, layout.rule_footer);
    if !model.step.offers_file() {
        canvas.text(
            layout.tray_note,
            TRAY_NOTE,
            Text::new(Role::Caption, palette.text_tertiary),
        );
    }
}

fn paint_progress(canvas: &Canvas, model: &Model, bounds: RECT) {
    let palette = &model.theme.palette;
    canvas.fill_shape(
        canvas.shape(bounds, Corner::Bar),
        palette.track(palette.page),
    );
    let permille = model.step.permille().unwrap_or(0) as i32;
    let filled = RECT {
        right: bounds.left + width(bounds) * permille / 1000,
        ..bounds
    };
    if width(filled) > 0 {
        canvas.fill_shape(canvas.shape(filled, Corner::Bar), palette.accent.base);
    }
}

fn paint_status(canvas: &Canvas, model: &Model, local: RECT) {
    let palette = &model.theme.palette;
    let text = status_text(model, local);
    let color = if model.step.is_failed() {
        palette.danger
    } else {
        palette.text
    };
    let style = Text::new(Role::BodyStrong, color);
    let style = if model.step.is_failed() {
        style.wrapping()
    } else {
        style
    };
    canvas.text(text.headline, &model.step.headline(), style);
    if let (Some(area), Some(detail)) = (text.detail, model.step.detail()) {
        canvas.text(
            area,
            &detail,
            Text::new(Role::Caption, palette.text_secondary),
        );
    }
}

fn paint_keys(canvas: &Canvas, model: &Model, bounds: RECT) {
    let columns: Vec<KeyColumn> = model
        .hints
        .iter()
        .map(|hint| KeyColumn {
            chords: &hint.chords,
            caption: hint.caption(model.tried.contains(&hint.action)),
        })
        .collect();
    paint_key_columns(
        canvas,
        (model.scale, &model.theme.palette),
        bounds,
        &columns,
    );
}

pub fn draw_item(item: &DRAWITEMSTRUCT, model: &Model) {
    let palette = &model.theme.palette;
    let surface = model.surface();
    match item.CtlID as usize {
        DONE_ID => ui::draw(
            item,
            &surface,
            Look::Button {
                tone: Tone::Primary,
                label: model.step.action_label(),
            },
        ),
        USE_FILE_ID => ui::draw(
            item,
            &surface,
            Look::Button {
                tone: Tone::Standard,
                label: USE_FILE_LABEL,
            },
        ),
        START_ID => ui::draw(
            item,
            &surface,
            Look::Toggle {
                on: unsafe { SendMessageW(item.hwndItem, BM_GETCHECK, None, None) }.0
                    == BST_CHECKED.0 as isize,
            },
        ),
        STATUS_ID => paint_backdrop(item, &surface, |canvas, local| {
            paint_status(canvas, model, local);
        }),
        PROGRESS_ID => paint_backdrop(item, &surface, |canvas, local| {
            paint_progress(canvas, model, local)
        }),
        HINT_ID => paint_backdrop(item, &surface, |canvas, local| {
            canvas.text(
                local,
                HINT,
                Text::new(Role::Caption, palette.text_secondary).wrapping(),
            );
        }),
        KEYS_ID => paint_backdrop(item, &surface, |canvas, local| {
            paint_keys(canvas, model, local)
        }),
        _ => {}
    }
}
