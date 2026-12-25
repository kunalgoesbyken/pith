use pith_core::{SECONDS_PER_MINUTE, Setting, WINDOW};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Item, Row, Sheet};
use super::super::model::Model;
use super::switch;
use crate::ui::Tone;

const OPEN: (&str, Tone) = ("Open", Tone::Standard);

const READS: &str = "Reads the text around your caret to write a suggestion. Skips password fields and terminals. Keeps counts, never your text.";

fn recent_caption() -> String {
    format!(
        "Uses text from windows you looked at in the last {} minutes, and says where it came from. Kept in memory only, cleared when you pause, lock or quit. Skips password boxes, sign-in pages, private windows and blocked apps.",
        WINDOW.as_secs() / SECONDS_PER_MINUTE
    )
}

const HIDE: &str = "Hides Pith's windows and suggestions from screen sharing, screenshots and the Snipping Tool. Turn off to include Pith in captures. Requires Windows 10 version 2004 or newer; older builds show an empty box.";
const ASK: &str = "Press a key you set in Shortcuts to ask about the window in front of you. Read once, only on that key, and shown with where it was found. Skips password boxes and private windows. Nothing is saved or sent.";

const FACT_CHECK: &str = "Offers a fix when a day, date, time, amount or number you type differs from a window you looked at or Memory. Careful on purpose: quiet when unsure.";

const NEARBY: &str = "Reads the subject, labels and last message near the box you type in. Never password boxes. Stays on this PC.";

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
    sheet.list(vec![
        Row::titled("Where your text goes").caption(&model.config.reach().footer()),
        Row::titled("What Pith reads").caption(READS),
        Row::titled("Hide Pith from screen sharing and screenshots")
            .caption(HIDE)
            .control(switch(
                "Hide Pith from screen sharing and screenshots",
                model.config.hide_from_capture,
                Setting::HideFromCapture,
            )),
        Row::titled("Use nearby text")
            .caption(NEARBY)
            .control(switch(
                "Use nearby text",
                model.config.nearby_context,
                Setting::NearbyContext,
            )),
        Row::titled("Use what I worked on recently")
            .caption(&recent_caption())
            .control(switch(
                "Use what I worked on recently",
                model.config.recent_work,
                Setting::RecentWork,
            )),
        Row::titled("Ask about what is on screen")
            .caption(ASK)
            .control(switch(
                "Ask about what is on screen",
                model.config.ask,
                Setting::Ask,
            )),
        Row::titled("Flag a different date, time or amount")
            .caption(FACT_CHECK)
            .control(switch(
                "Flag a different date, time or amount",
                model.config.fact_check,
                Setting::FactCheck,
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
            "Closes Pith. Removes the model, Memory, About you and Your style. Settings are kept, and the model downloads again.",
            ("Delete", Tone::Danger),
            UiEvent::DeleteData,
        ),
    ]);
}
