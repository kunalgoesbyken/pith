use std::time::{Duration, Instant};

use pith_core::{Action, Correction, Glimpse, Setting};
use pith_windows::{Inbound, KeyAction, UiEvent};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::EM_UNDO;
use windows::Win32::UI::WindowsAndMessaging::SetWindowTextW;
use windows::core::PCWSTR;

use crate::common::wide;
use crate::harness::edit::{get_text, select_range, send, send_text, text_length};
use crate::harness::rig::Rig;
use crate::harness::window::Field;

const KEY_GAP_MS: u64 = 20;
const SNAPSHOT_GAP: Duration = Duration::from_millis(70);
const OFFER_WAIT: Duration = Duration::from_secs(5);
const QUIET_WAIT: Duration = Duration::from_millis(1600);

struct Evidence {
    app: &'static str,
    title: &'static str,
    text: &'static str,
}

const EVIDENCE: [Evidence; 11] = [
    Evidence {
        app: "chrome.exe",
        title: "Calendar - Google Chrome",
        text: "Orchard budget review meeting for quarterly planning is on Thursday at 3 pm in Room Fig.",
    },
    Evidence {
        app: "outlook.exe",
        title: "Inbox - Outlook",
        text: "Zeppelin offsite planning dinner is scheduled on March 14 with the whole team. Annual shareholder review of Kestrel is on June 3, 2026.",
    },
    Evidence {
        app: "excel.exe",
        title: "Budget - Excel",
        text: "The marketing spend approved for the Falcons campaign is $42,000.",
    },
    Evidence {
        app: "teams.exe",
        title: "Registrations - Teams",
        text: "Workshop registration for the Pegasus offsite has 14 people confirmed.",
    },
    Evidence {
        app: "slack.exe",
        title: "Analytics - Slack",
        text: "The conversion rate for the Panther pricing experiment reached 15% on Monday.",
    },
    Evidence {
        app: "notion.exe",
        title: "Board - Notion",
        text: "Board meeting for the annual Osprey review is on 5 April.",
    },
    Evidence {
        app: "figma.exe",
        title: "Launch - Figma",
        text: "Product launch rehearsal for the Ravenna webinar runs Thursday and Friday at 3 pm.",
    },
    Evidence {
        app: "linear.exe",
        title: "Security - Linear",
        text: "Security review for the Condors onboarding might be on Wednesday. Security review for the Merlins onboarding starts at 2 pm.",
    },
    Evidence {
        app: "onenote.exe",
        title: "Retreat - OneNote",
        text: "Retreat venue booking for the Lighthouse retreat is on May 3.",
    },
    Evidence {
        app: "winword.exe",
        title: "Travel - Word",
        text: "Travel allowance for the Herons trip is 5,000 EUR. Travel allowance for the Kittens trip starts on 1 June.",
    },
    Evidence {
        app: "sheets.exe",
        title: "Amounts - Sheets",
        text: "The catering deposit confirmed for the Basilica gala dinner is $1,500.
The ticket price announced for the Violet recital season is $12.50.
The seed round closed for the Cobalt startup is $5 million.
The scholarship fund pledged for the Mango cohort is Rs 1,50,000.
The vendor retainer agreed for the Quartz summit is $2,000.",
    },
];

struct Offers {
    typed: &'static str,
    boundary: &'static str,
    word: &'static str,
    replacement: &'static str,
}

const OFFERS: [Offers; 15] = [
    Offers {
        typed: "the orchard budget review meeting for quarterly planning is on Friday",
        boundary: " ",
        word: "Friday",
        replacement: "Thursday",
    },
    Offers {
        typed: "the orchard budget review meeting for quarterly planning starts at 4 pm",
        boundary: " ",
        word: "4 pm",
        replacement: "3 pm",
    },
    Offers {
        typed: "the orchard budget review meeting for quarterly planning starts at 4pm",
        boundary: " ",
        word: "4pm",
        replacement: "3 pm",
    },
    Offers {
        typed: "the orchard budget review meeting for quarterly planning starts at 16:00",
        boundary: " ",
        word: "16:00",
        replacement: "3 pm",
    },
    Offers {
        typed: "the orchard budget review meeting for quarterly planning is on Monday",
        boundary: ".",
        word: "Monday",
        replacement: "Thursday",
    },
    Offers {
        typed: "the zeppelin offsite planning dinner is on March 15",
        boundary: " ",
        word: "March 15",
        replacement: "March 14",
    },
    Offers {
        typed: "the zeppelin offsite planning dinner is on 15 March",
        boundary: " ",
        word: "15 March",
        replacement: "March 14",
    },
    Offers {
        typed: "the marketing spend approved for the falcons campaign is $24,000",
        boundary: " ",
        word: "$24,000",
        replacement: "$42,000",
    },
    Offers {
        typed: "workshop registration for the pegasus offsite has 12 people",
        boundary: " ",
        word: "12 people",
        replacement: "14 people",
    },
    Offers {
        typed: "the conversion rate for the panther pricing experiment reached 20%",
        boundary: " ",
        word: "20%",
        replacement: "15%",
    },
    Offers {
        typed: "the board meeting for the annual osprey review is on 3rd April",
        boundary: " ",
        word: "3rd April",
        replacement: "5 April",
    },
    Offers {
        typed: "the product launch rehearsal for the ravenna webinar starts at 5 pm",
        boundary: " ",
        word: "5 pm",
        replacement: "3 pm",
    },
    Offers {
        typed: "the security review for the merlins onboarding starts at 4 pm",
        boundary: " ",
        word: "4 pm",
        replacement: "2 pm",
    },
    Offers {
        typed: "the retreat venue booking for the lighthouse retreat is on May 5",
        boundary: " ",
        word: "May 5",
        replacement: "May 3",
    },
    Offers {
        typed: "the travel allowance for the kittens trip starts on 3 June",
        boundary: " ",
        word: "3 June",
        replacement: "1 June",
    },
];

const LONG_NUMBERS: [Offers; 2] = [
    Offers {
        typed: "the catering deposit confirmed for the basilica gala dinner is $1,200",
        boundary: ".",
        word: "$1,200",
        replacement: "$1,500",
    },
    Offers {
        typed: "the ticket price announced for the violet recital season is $12.30",
        boundary: ".",
        word: "$12.30",
        replacement: "$12.50",
    },
];

const MID_NUMBER: [(&str, &str); 5] = [
    (
        "the catering deposit confirmed for the basilica gala dinner is $1",
        ",",
    ),
    (
        "the ticket price announced for the violet recital season is $12",
        ".",
    ),
    ("the seed round closed for the cobalt startup is $5", " "),
    (
        "the scholarship fund pledged for the mango cohort is Rs 1",
        ",",
    ),
    (
        "the scholarship fund pledged for the mango cohort is RS 1",
        ",",
    ),
];

const QUIET: &[&str] = &[
    "the orchard budget review meeting for quarterly planning is on Thursday",
    "the orchard budget review meeting for quarterly planning starts at 15:00",
    "the orchard budget review meeting for quarterly planning starts at 3 pm",
    "maybe the orchard budget review meeting for quarterly planning is on Saturday",
    "the orchard budget review meeting for quarterly planning is not on Saturday",
    "we moved the orchard budget review meeting for quarterly planning to Saturday",
    "can we do the orchard budget review meeting for quarterly planning on Saturday",
    "let's hold the orchard budget review meeting for quarterly planning on Saturday",
    "the orchard budget review meeting for quarterly planning is every Saturday",
    "the orchard budget review meeting for quarterly planning is next Saturday",
    "the orchard budget review meeting for quarterly planning starts at 5 pm IST",
    "the orchard budget review meeting for quarterly planning is on Saturday morning",
    "the orchard budget review meeting for quarterly planning runs from 4 to 5 pm",
    "the orchard budget review meeting for quarterly planning is on Saturday or Sunday",
    "the orchard budget review meeting for quarterly planning is on Saturday and Sunday",
    "lunch with the orchard team is on Saturday",
    "the dentist appointment is on Saturday",
    "the zeppelin offsite planning dinner is on 14th March",
    "the zeppelin offsite planning dinner is on March 15, 2026",
    "the annual shareholder review of kestrel is on June 3, 2025",
    "the marketing spend approved for the falcons campaign is $42000",
    "the marketing spend approved for the falcons campaign is $42,000",
    "the marketing spend approved for the falcons campaign is approximately $24,000",
    "the marketing spend approved for the falcons campaign is 24,000 EUR",
    "the marketing spend approved for the falcons campaign is $24,000 or $30,000",
    "workshop registration for the pegasus offsite has 12 days",
    "workshop registration for the pegasus offsite has 14 people",
    "the product launch rehearsal for the ravenna webinar is on Monday",
    "the security review for the condors onboarding is on Monday",
    "the travel allowance for the herons trip is $4,000",
    "invoice INV-2024-15 for the marketing spend approved for the falcons campaign is 24,000",
];

fn cue_offer(action: &Action) -> Option<&Correction> {
    match action {
        Action::Offer { correction, .. } if correction.cue.is_some() => Some(correction),
        _ => None,
    }
}

fn cue_offers(seen: &[Action]) -> Vec<&Correction> {
    seen.iter().filter_map(cue_offer).collect()
}

fn type_clause(rig: &Rig, field: Field, typed: &str, boundary: &str) {
    rig.fresh(field, "");
    rig.type_slowly(field.edit, typed, KEY_GAP_MS);
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, boundary);
}

fn offered(rig: &Rig) -> Option<Correction> {
    let (action, _) = rig.wait_for(OFFER_WAIT, |action| cue_offer(action).is_some())?;
    cue_offer(&action).cloned()
}

fn prepare(rig: &mut Rig) {
    rig.apply(Setting::RecentWork(true));
    rig.apply(Setting::FactCheck(true));
    for evidence in &EVIDENCE {
        rig.inbox.post(Inbound::Seen(Glimpse {
            app: evidence.app.to_string(),
            title: evidence.title.to_string(),
            text: evidence.text.to_string(),
            at: Instant::now(),
            window: 0,
        }));
    }
    rig.settle(Duration::from_millis(600));
}

fn typing_on_is_not_declining(rig: &mut Rig) {
    let field = rig.a;
    let typed = "the vendor retainer agreed for the quartz summit is $1";
    type_clause(rig, field, typed, ",");
    let first = offered(rig);
    rig.check(
        "cue: a number that may still grow is flagged only when no source continues it",
        first.is_some(),
        format!("{first:?}"),
    );
    send_text(field.edit, "5");
    rig.settle(Duration::from_millis(500));
    let end = text_length(field.edit);
    select_range(field.edit, end - 2, end);
    send_text(field.edit, "");
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, ",");
    let again = offered(rig);
    rig.check(
        "cue: typing on through a number does not decline the partial",
        again.is_some(),
        format!("{again:?}"),
    );
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(500));
}

pub(crate) fn cue_applies(rig: &mut Rig) {
    let field = rig.a;
    prepare(rig);
    offers_are_made(rig, &OFFERS);
    type_clause(
        rig,
        field,
        "the orchard budget review meeting for quarterly planning is on Tuesday",
        " ",
    );
    let offer = offered(rig);
    rig.check(
        "cue: the pill names where the other value came from",
        offer.as_ref().is_some_and(|correction| {
            correction
                .cue
                .as_ref()
                .is_some_and(|cue| cue.label.contains("Chrome") && cue.label.contains("Calendar"))
        }),
        format!("{offer:?}"),
    );
    let before = get_text(field.edit);
    rig.key(KeyAction::Accept);
    let seen = rig.settle(Duration::from_millis(1500));
    let after = get_text(field.edit);
    rig.check(
        "cue: accept swaps exactly the value and keeps the space",
        after == "the orchard budget review meeting for quarterly planning is on Thursday "
            && before == "the orchard budget review meeting for quarterly planning is on Tuesday ",
        format!("before {before:?}, after {after:?}, {seen:?}"),
    );
    let undone = send(field.edit, EM_UNDO, 0, 0) != 0;
    rig.check(
        "cue: one undo restores what was typed",
        undone && get_text(field.edit) == before,
        format!("{:?}", get_text(field.edit)),
    );
    type_clause(
        rig,
        field,
        "the orchard budget review meeting for quarterly planning is on Wednesday",
        " ",
    );
    rig.check(
        "cue: setup offers the fix again",
        offered(rig).is_some(),
        String::new(),
    );
    rig.key(KeyAction::Dismiss);
    let seen = rig.settle(Duration::from_millis(1000));
    rig.check(
        "cue: Esc hides it and changes nothing",
        get_text(field.edit)
            == "the orchard budget review meeting for quarterly planning is on Wednesday "
            && !seen
                .iter()
                .any(|action| matches!(action, Action::Replace { .. })),
        format!("{:?}", get_text(field.edit)),
    );
    let end = text_length(field.edit);
    select_range(field.edit, end - 1, end);
    send_text(field.edit, "");
    std::thread::sleep(SNAPSHOT_GAP);
    send_text(field.edit, " ");
    let seen = rig.settle(QUIET_WAIT);
    rig.check(
        "cue: a dismissed fix is not offered again",
        cue_offers(&seen).is_empty(),
        format!("{seen:?}"),
    );
    offers_are_made(rig, &LONG_NUMBERS);
    typing_on_is_not_declining(rig);
}

fn offers_are_made(rig: &mut Rig, cases: &[Offers]) {
    let field = rig.a;
    for case in cases {
        type_clause(rig, field, case.typed, case.boundary);
        let offer = offered(rig);
        rig.check(
            &format!("cue: {:?} is offered {:?}", case.word, case.replacement),
            offer.as_ref().is_some_and(|correction| {
                correction.word == case.word
                    && correction.replacement == case.replacement
                    && correction.boundary == case.boundary
            }),
            format!("{offer:?}"),
        );
    }
}

fn quiet(rig: &mut Rig, name: &str, typed: &str) {
    quiet_at(rig, name, typed, " ");
}

fn quiet_at(rig: &mut Rig, name: &str, typed: &str, boundary: &str) {
    let field = rig.a;
    type_clause(rig, field, typed, boundary);
    let seen = rig.settle(QUIET_WAIT);
    rig.check(
        &format!("cue stays quiet: {name}"),
        cue_offers(&seen).is_empty(),
        format!("{:?}", cue_offers(&seen)),
    );
}

fn retitle(window: isize, title: &str) {
    let title = wide(title);
    unsafe {
        let _ = SetWindowTextW(HWND(window as _), PCWSTR(title.as_ptr()));
    }
}

pub(crate) fn cue_stays_quiet(rig: &mut Rig) {
    prepare(rig);
    for typed in QUIET {
        quiet(rig, typed, typed);
    }
    for (typed, boundary) in MID_NUMBER {
        quiet_at(
            rig,
            &format!("{typed}{boundary} could still become a longer number"),
            typed,
            boundary,
        );
    }
    let host = rig.a.host;
    let sentence = "the orchard budget review meeting for quarterly planning is on Sunday";
    rig.apply(Setting::FactCheck(false));
    quiet(rig, "the setting is off", sentence);
    rig.apply(Setting::FactCheck(true));
    let app = rig.read(rig.a).map(|snapshot| snapshot.app);
    rig.use_field(rig.a);
    if let Some(app) = app {
        rig.apply(Setting::Block(app.clone()));
        quiet(rig, "the app is blocked", sentence);
        rig.apply(Setting::Unblock(app));
    }
    retitle(host, "Pith e2e target - InPrivate");
    quiet(rig, "the window is private", sentence);
    retitle(host, "Pith e2e target");
    standing_facts_are_not_dated(rig);
    rig.apply(Setting::FactCheck(false));
    rig.apply(Setting::RecentWork(false));
}

fn standing_facts_are_not_dated(rig: &mut Rig) {
    let field = rig.a;
    rig.apply(Setting::RecentWork(false));
    rig.apply(Setting::AboutYou(true));
    rig.inbox.post(Inbound::Ui(UiEvent::SaveAbout(
        [
            "The orchard budget review meeting for quarterly planning is on Thursday.",
            "The marketing spend approved for the Falcons campaign is $42,000.",
        ]
        .join(
            "
",
        ),
    )));
    rig.settle(Duration::from_millis(600));
    quiet(
        rig,
        "a saved fact does not flag a weekday",
        "the orchard budget review meeting for quarterly planning is on Friday",
    );
    type_clause(
        rig,
        field,
        "the marketing spend approved for the falcons campaign is $34,000",
        " ",
    );
    let offer = offered(rig);
    rig.check(
        "cue: a saved fact can still flag an amount",
        offer
            .as_ref()
            .is_some_and(|correction| correction.replacement == "$42,000"),
        format!("{offer:?}"),
    );
    rig.key(KeyAction::Dismiss);
    rig.inbox
        .post(Inbound::Ui(UiEvent::SaveAbout(String::new())));
    rig.apply(Setting::AboutYou(false));
    rig.apply(Setting::RecentWork(true));
}
