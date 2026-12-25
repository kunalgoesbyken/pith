use pith_core::{
    CALENDAR_AHEAD_DAYS, CALENDAR_BACK_DAYS, SOURCE_RETENTION_DAYS, Setting, SourceKind,
};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet};
use super::super::model::Model;
use super::privacy::event_row;
use super::switch;
use crate::ui::Tone;

fn intro() -> String {
    format!(
        "Off until you turn each one on. Read straight from the source to this PC, encrypted with your Windows account, kept {SOURCE_RETENTION_DAYS} days at most, never sent. Details are in using-pith.md."
    )
}

fn calendar() -> String {
    format!(
        "Events from a .ics file or a private iCal address. That address is the only network use. Reads {CALENDAR_BACK_DAYS} day back to {CALENDAR_AHEAD_DAYS} days ahead."
    )
}

const CALENDAR_LINK: &str = "Paste a secret iCal address (Google Calendar, Outlook on the web) or pick a .ics file. An address is kept encrypted and not shown again.";

const OUTLOOK: &str = "Classic Outlook, only while it is already open. Reads events and the subject and sender of recent mail. Never mail bodies.";

const THUNDERBIRD: &str = "Reads your Thunderbird Inbox and Sent files, read-only: sender, subject and first lines of recent mail.";

fn title(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Calendar => "Calendar",
        SourceKind::Outlook => "Outlook desktop mail and calendar",
        SourceKind::Thunderbird => "Thunderbird mail",
    }
}

fn description(kind: SourceKind) -> String {
    match kind {
        SourceKind::Calendar => calendar(),
        SourceKind::Outlook => OUTLOOK.to_string(),
        SourceKind::Thunderbird => THUNDERBIRD.to_string(),
    }
}

fn on(model: &Model, kind: SourceKind) -> bool {
    match kind {
        SourceKind::Calendar => model.config.source_calendar,
        SourceKind::Outlook => model.config.source_outlook,
        SourceKind::Thunderbird => model.config.source_thunderbird,
    }
}

fn detail(model: &Model, kind: SourceKind) -> &str {
    model
        .overview
        .sources
        .lines
        .iter()
        .find(|line| line.kind == kind)
        .map_or("", |line| line.detail.as_str())
}

pub fn build(model: &Model, sheet: &mut Sheet) {
    sheet.heading("Connected sources");
    let mut rows = vec![Row::titled("What this is").caption(&intro())];
    for kind in SourceKind::ALL {
        let caption = format!("{} {}", description(kind), detail(model, kind));
        rows.push(
            Row::titled(title(kind))
                .caption(caption.trim())
                .control(switch(title(kind), on(model, kind), move |on| {
                    Setting::Source(kind, on)
                })),
        );
    }
    sheet.list(rows);
    let saved = &model.overview.sources.calendar;
    sheet.list(vec![
        Row::titled("Calendar file or link").caption(format!("{CALENDAR_LINK} {saved}").trim()),
    ]);
    sheet.field((Field::Calendar, "Calendar file or link"), "", 1);
    sheet.list(vec![Row::titled("Use this calendar").buttons(vec![
        Item::button("Save", Tone::Primary, Action::SaveCalendar).named("Save calendar"),
        Item::button("Choose file\u{2026}", Tone::Standard, Action::ChooseCalendarFile)
            .named("Choose calendar file"),
    ])]);
    let mut forget = vec![event_row(
        "Read again now",
        "Reads every source that is on, now.",
        ("Refresh", Tone::Standard),
        UiEvent::RefreshSources,
    )];
    for kind in SourceKind::ALL {
        let tail = if kind == SourceKind::Calendar {
            " and the saved file or link"
        } else {
            ""
        };
        forget.push(event_row(
            &format!("Forget {}", title(kind)),
            &format!("Turns it off and removes what Pith read from it{tail}."),
            ("Forget", Tone::Danger),
            UiEvent::ForgetSource(kind),
        ));
    }
    sheet.list(forget);
}
