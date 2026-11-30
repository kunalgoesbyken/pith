use pith_core::Setting;

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet};
use super::super::model::Model;
use super::switch;
use crate::ui::Tone;

const OPEN: (&str, Tone) = ("Open", Tone::Standard);

const READS: &str = "Pith reads the text around your caret in the field you are typing in, to write a suggestion. It skips password fields and terminals, and keeps counts, never your text.";

const RECENT: &str = "Remembers text from the windows you looked at in the last 45 minutes, so a suggestion can use a date or a detail from them, and says where it came from. Kept in memory only, never saved, and forgotten when you pause, lock your PC or quit. Never password boxes, sign-in pages, private windows or blocked apps.";

const NEARBY: &str = "Reads the subject, labels and last message beside the box you type in. Never password boxes. Stays on this PC.";

pub(super) fn event_row(
    title: &str,
    caption: &str,
    (label, tone): (&str, Tone),
    event: UiEvent,
) -> Row {
    Row::titled(title)
        .caption(caption)
        .control(Item::button(label, tone, Action::Emit(event)).named(title))
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    sheet.heading("Privacy");
    sheet.list(vec![
        Row::titled("Where your text goes").caption(&model.config.reach().footer()),
        Row::titled("What Pith reads").caption(READS),
        Row::titled("Use nearby text")
            .caption(NEARBY)
            .control(switch(
                "Use nearby text",
                model.config.nearby_context,
                Setting::NearbyContext,
            )),
        Row::titled("Use what I worked on recently")
            .caption(RECENT)
            .control(switch(
                "Use what I worked on recently",
                model.config.recent_work,
                Setting::RecentWork,
            )),
    ]);
    super::style::build(model, sheet);
    sheet.heading("Your data");
    sheet.list(vec![
        event_row(
            "Open data folder",
            "The model and log live on this PC.",
            OPEN,
            UiEvent::OpenDataFolder,
        ),
        event_row(
            "Open settings file",
            "Every setting, including the ones not shown here.",
            OPEN,
            UiEvent::OpenConfigFile,
        ),
        event_row(
            "Copy diagnostics",
            "Version, system, model, settings and the last log lines. No text you typed.",
            ("Copy", Tone::Standard),
            UiEvent::CopyDiagnostics,
        ),
        event_row(
            "Reset stats",
            "The counts never leave this PC.",
            ("Reset", Tone::Danger),
            UiEvent::ResetStats,
        ),
        event_row(
            "Delete model and data",
            "Settings are kept. The model downloads again.",
            ("Delete", Tone::Danger),
            UiEvent::DeleteData,
        ),
    ]);
}
