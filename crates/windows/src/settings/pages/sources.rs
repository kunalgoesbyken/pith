use pith_core::{Setting, SourceKind};

use super::super::UiEvent;
use super::super::action::Action;
use super::super::layout::{Field, Item, Row, Sheet};
use super::super::model::Model;
use super::privacy::event_row;
use super::switch;
use crate::ui::Tone;

const INTRO: &str = "Lets Pith use your calendar and mail when they fit what you write, and say where each fact came from. Everything is off until you turn it on. Data goes from the source straight to this PC, is encrypted with your Windows account, is kept for at most 30 days, never goes in the log and is never sent anywhere. Not used while Pith is paused or when a remote server is set.";

const CALENDAR: &str = "Events from a .ics file or folder, or from the private address of Google Calendar or Outlook. The only network use is that one address you paste. Reads yesterday to two weeks ahead, every 30 minutes.";

const CALENDAR_LINK: &str = "Paste the secret iCal address (Google Calendar: Settings, Integrate calendar) or pick a .ics file. The address is kept encrypted and never shown again.";

const OUTLOOK: &str = "Classic Outlook, only while it is already running (Pith never starts it). Reads the next two weeks of events and the subject and sender of mail from the last 14 days in Inbox and Sent, every 15 minutes. Never reads mail bodies, so Outlook shows no security prompt. New Outlook is not supported.";

const THUNDERBIRD: &str = "Reads the last part of the Inbox and Sent folders of your Thunderbird profile, read-only: sender, subject and the first lines of mail from the last 14 days, every 15 minutes. Skips deleted, spam and private mail.";

fn description(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Calendar => CALENDAR,
        SourceKind::Outlook => OUTLOOK,
        SourceKind::Thunderbird => THUNDERBIRD,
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
    let mut rows = vec![Row::titled("What this is").caption(INTRO)];
    for kind in SourceKind::ALL {
        let caption = format!("{} {}", description(kind), detail(model, kind));
        rows.push(
            Row::titled(kind.label())
                .caption(caption.trim())
                .control(switch(kind.label(), on(model, kind), move |on| {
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
            &format!("Forget {}", kind.label()),
            &format!("Turns it off and removes what Pith read from it{tail}."),
            ("Forget", Tone::Danger),
            UiEvent::ForgetSource(kind),
        ));
    }
    sheet.list(forget);
}
