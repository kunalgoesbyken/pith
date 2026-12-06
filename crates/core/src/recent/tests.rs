use std::time::{Duration, Instant};

use super::glimpse::MAX_WINDOW_CHARS;
use super::rank::select;
use super::store::Window;
use super::{Glimpse, Recall, Recalled, Recent, WINDOW};
use crate::apps::TESTED;
use crate::{Config, FieldSnapshot, Memory, Primer, Profile, build};

const CALENDAR: &str = "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team.\nDentist appointment on Friday morning at nine.\nQuarterly budget review moved to next Tuesday afternoon.";
const QUOTE: &str = "Harbor Catering quote for the offsite: the total is $4,200 for thirty people including drinks.\nDelivery is included in the price.";
const CHAT: &str = "Priya says the new ramen place downtown is open late on weekends.\nMike will bring his sister to dinner tonight.";

fn config() -> Config {
    Config {
        recent_work: true,
        apps: &TESTED,
        ..Config::default()
    }
}

fn seen(recent: &mut Recent, config: &Config, app: &str, title: &str, text: &str, at: Instant) {
    recent.see(
        Glimpse {
            app: app.into(),
            title: title.into(),
            text: text.into(),
            at,
            window: 0,
        },
        config,
    );
}

fn corpus(now: Instant) -> Recent {
    let mut recent = Recent::default();
    let config = config();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        CALENDAR,
        now,
    );
    seen(
        &mut recent,
        &config,
        "outlook",
        "Quote - Outlook",
        QUOTE,
        now,
    );
    seen(
        &mut recent,
        &config,
        "chrome",
        "Chat - Google Chrome",
        CHAT,
        now,
    );
    recent
}

fn field(before: &str) -> FieldSnapshot {
    FieldSnapshot {
        field_id: 1,
        app: "notepad".into(),
        window_title: "Draft".into(),
        window_key: "Draft".into(),
        before: before.into(),
        ..Default::default()
    }
}

fn select_recent(
    recent: &Recent,
    field: &FieldSnapshot,
    config: &Config,
    now: Instant,
) -> Recalled {
    select(
        (recent, &Profile::default(), &Memory::default()),
        field,
        config,
        now,
    )
}

fn picked(recent: &Recent, before: &str, now: Instant) -> Vec<String> {
    select_recent(recent, &field(before), &config(), now)
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn recalls_the_relevant_snippet_and_nothing_for_unrelated_text() {
    let now = Instant::now();
    let recent = corpus(now);
    let rows = [
        (
            "Hi Priya, can we confirm the offsite kickoff on",
            "Offsite kickoff",
        ),
        (
            "Thanks for the quote. The catering total price is",
            "Harbor Catering",
        ),
    ];
    for (before, expected) in rows {
        let found = picked(&recent, before, now);
        assert!(
            found.first().is_some_and(|line| line.contains(expected)),
            "{before:?} -> {found:?}"
        );
    }
    for before in [
        "How was your weekend and the weather",
        "the is at of and",
        "",
        "   ",
        "你好世界和平",
    ] {
        assert_eq!(
            picked(&recent, before, now),
            Vec::<String>::new(),
            "{before:?}"
        );
    }
}

#[test]
fn old_entries_are_never_used_and_are_dropped() {
    let now = Instant::now();
    let mut recent = corpus(now);
    let before = "Hi, can we confirm the offsite kickoff on";
    assert!(!picked(&recent, before, now + WINDOW).is_empty());
    assert!(picked(&recent, before, now + WINDOW + Duration::from_nanos(1)).is_empty());
    assert!(!recent.expire(now + WINDOW));
    assert!(recent.expire(now + WINDOW + Duration::from_nanos(1)));
    assert!(recent.is_empty());
}

#[test]
fn stays_inside_its_size_budget_for_hostile_input() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    let line = "The quarterly report covers revenue growth and hiring plans across every region. ";
    let huge = line.repeat(100_000);
    seen(&mut recent, &config, "chrome", "Huge", &huge, now);
    let one_line = "x".repeat(200_000);
    seen(&mut recent, &config, "chrome", "One line", &one_line, now);
    let numbered: String = (0..10_000)
        .map(|n| format!("Meeting number {n} starts at noon in the main hall\n"))
        .collect();
    seen(&mut recent, &config, "chrome", "Numbers", &numbered, now);
    assert!(recent.windows() <= 3);
    assert!(recent.bytes() <= MAX_WINDOW_CHARS * 4 * recent.windows());
    let mut many = Recent::default();
    for n in 0..100 {
        let text = format!("Window number {n} says that the plan for project {n} is on track.");
        seen(
            &mut many,
            &config,
            "chrome",
            &format!("Window {n}"),
            &text,
            now,
        );
    }
    assert_eq!(many.windows(), 16);
    let mut exact = Recent::default();
    for n in 0..16 {
        let text = format!("Window number {n} says that the plan for project {n} is on track.");
        seen(
            &mut exact,
            &config,
            "chrome",
            &format!("Window {n}"),
            &text,
            now,
        );
    }
    assert_eq!(exact.windows(), 16);
    let text = "A seventeenth window says that the plan for the new project is on track.";
    seen(&mut exact, &config, "chrome", "Window 16", text, now);
    assert_eq!(exact.windows(), 16);
}

#[test]
fn a_window_stays_within_its_snippet_and_character_caps() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    let numbered: String = (0..10_000)
        .map(|n| format!("Meeting number {n} starts at noon in the main hall\n"))
        .collect();
    seen(&mut recent, &config, "chrome", "Numbers", &numbered, now);
    let found = select_recent(
        &recent,
        &field("Is meeting number 42 at noon in the main hall and"),
        &config,
        now,
    )
    .lines()
    .count();
    assert!(found <= 2);
    assert!(recent.bytes() <= 8000);
}

#[test]
fn guarded_apps_titles_and_modes_store_nothing() {
    let now = Instant::now();
    let on = config();
    let text = "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team.";
    let rows = [
        ("1Password", "Vault", true),
        ("KeePass", "Vault", true),
        ("Code", "main.rs", true),
        ("chrome", "Work - Google Chrome (Incognito)", true),
        ("msedge", "Work - InPrivate - Microsoft Edge", true),
        ("firefox", "Mozilla Firefox Private Browsing", true),
        ("chrome", "Sign in - Google Accounts", true),
        ("chrome", "Log in to your bank", true),
        ("chrome", "Reset password", true),
        ("", "Anything", true),
        ("chrome", "Calendar", false),
        ("chrome", "", false),
    ];
    for (app, title, blocked) in rows {
        let mut recent = Recent::default();
        seen(&mut recent, &on, app, title, text, now);
        assert_eq!(recent.is_empty(), blocked, "{app} / {title}");
    }
    for off in [
        Config {
            recent_work: false,
            ..on.clone()
        },
        Config {
            enabled: false,
            ..on.clone()
        },
        Config {
            remote_url: Some("https://example.com".into()),
            ..on.clone()
        },
    ] {
        let mut recent = Recent::default();
        seen(&mut recent, &off, "chrome", "Calendar", text, now);
        assert!(recent.is_empty());
    }
}

#[test]
fn secrets_and_links_are_dropped_before_storage() {
    let now = Instant::now();
    let config = config();
    let lines = [
        "My card number is 4242 4242 4242 4242 and it expires next year.",
        "The access key is sk9fj3k2l1m4n5b6v7c8x9z0a1s2d3f4g5 for the server.",
        "Open https://example.com/reset?token=abc to continue with the form.",
        "Your password is hunter two and you should change it soon.",
        "Your verification code arrives by text message within a minute.",
    ];
    for line in lines {
        let mut recent = Recent::default();
        seen(&mut recent, &config, "chrome", "Page", line, now);
        assert!(recent.is_empty(), "{line}");
    }
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Page",
        "Call Dana on +1 415 555 0100 about the invoice of $1,250.00 due 2026-12-05.",
        now,
    );
    assert_eq!(recent.windows(), 1);
}

#[test]
fn the_same_window_is_replaced_and_duplicate_text_is_kept_once() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        CALENDAR,
        now,
    );
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        QUOTE,
        now,
    );
    assert_eq!(recent.windows(), 1);
    assert!(
        picked(&recent, "Is the catering total price", now)
            .iter()
            .any(|l| l.contains("Harbor"))
    );
    assert!(picked(&recent, "the dentist appointment on Friday", now).is_empty());
    seen(&mut recent, &config, "outlook", "Copy", QUOTE, now);
    assert_eq!(recent.windows(), 1);
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        "",
        now,
    );
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        "  \n\t ",
        now,
    );
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        "\u{200b}\u{200d}",
        now,
    );
    assert!(recent.is_empty());
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        QUOTE,
        now,
    );
    assert_eq!(recent.windows(), 1);
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome (Incognito)",
        QUOTE,
        now,
    );
    assert!(recent.is_empty());
}

#[test]
fn skips_its_own_window_and_what_is_already_typed() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(&mut recent, &config, "notepad", "Draft", CALENDAR, now);
    assert!(picked(&recent, "can we confirm the offsite kickoff on", now).is_empty());
    let draft = "The quarterly budget review moved to Tuesday afternoon in the main hall.";
    let filler = "We also need to talk about hiring plans and the travel policy. ".repeat(6);
    let mut recent = Recent::default();
    seen(&mut recent, &config, "outlook", "Re: Budget", draft, now);
    let before = format!("{draft} {filler}Can we confirm the quarterly budget review on");
    assert!(picked(&recent, &before, now).is_empty());
    let mut recent = corpus(now);
    let typed = "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team. Can we confirm the kickoff on";
    assert!(
        picked(&recent, typed, now)
            .iter()
            .all(|line| !line.starts_with("Offsite kickoff on Thursday"))
    );
    recent.clear();
    assert!(recent.is_empty());
}

#[test]
fn works_in_other_scripts() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar",
        "बैठक गुरुवार को दोपहर तीन बजे कमरा बी में होगी और सबको आना है।\n会议定于下周四下午三点在二号会议室举行，请各位准时参加。\nDie Besprechung findet am Donnerstag um fünfzehn Uhr im Raum B statt.",
        now,
    );
    let rows = [
        ("बैठक गुरुवार को दोपहर", "बैठक"),
        ("请确认会议下周四下午", "会议"),
        ("Wann findet die Besprechung am Donnerstag", "Besprechung"),
    ];
    for (before, expected) in rows {
        let found = picked(&recent, before, now);
        assert!(
            found.iter().any(|line| line.contains(expected)),
            "{before} -> {found:?}"
        );
    }
    assert!(picked(&recent, "下", now).is_empty());
}

#[test]
fn the_pick_stays_put_while_typing_and_changes_with_the_sentence() {
    let now = Instant::now();
    let recent = corpus(now);
    let config = config();
    let mut recall = Recall::default();
    let first = recall.pick(
        (&recent, &Profile::default(), &Memory::default()),
        &field("Hi Priya. Can we confirm the offsite kickoff on"),
        &config,
        now,
    );
    assert!(!first.is_empty());
    let typed = recall.pick(
        (&recent, &Profile::default(), &Memory::default()),
        &field("Hi Priya. Can we confirm the offsite kickoff on Thursday and the catering"),
        &config,
        now,
    );
    assert_eq!(first, typed);
    let next = recall.pick(
        (&recent, &Profile::default(), &Memory::default()),
        &field(
            "Hi Priya. Can we confirm the offsite kickoff on Thursday? Is the catering total price",
        ),
        &config,
        now,
    );
    assert_ne!(first, next);
    let moved = FieldSnapshot {
        field_id: 2,
        ..field("Is the catering total price")
    };
    assert!(
        !recall
            .pick(
                (&recent, &Profile::default(), &Memory::default()),
                &moved,
                &config,
                now
            )
            .is_empty()
    );
    let late = recall.pick(
        (&recent, &Profile::default(), &Memory::default()),
        &moved,
        &config,
        now + WINDOW + Duration::from_secs(1),
    );
    assert!(late.is_empty());
    let blocked = FieldSnapshot {
        app: "Code".into(),
        ..moved.clone()
    };
    assert!(
        recall
            .pick(
                (&recent, &Profile::default(), &Memory::default()),
                &blocked,
                &config,
                now
            )
            .is_empty()
    );
    let password = FieldSnapshot {
        is_password: true,
        ..moved
    };
    assert!(
        recall
            .pick(
                (&recent, &Profile::default(), &Memory::default()),
                &password,
                &config,
                now
            )
            .is_empty()
    );
}

#[test]
fn names_the_source_only_when_the_text_uses_a_new_detail() {
    let now = Instant::now();
    let recent = corpus(now);
    let before = "Hi Priya, can we confirm the offsite kickoff on";
    let recalled = select_recent(&recent, &field(before), &config(), now);
    assert_eq!(
        label_of(&recalled, "Thursday at 3 pm", before),
        Some("from Chrome: Calendar".to_string())
    );
    assert_eq!(
        recalled.source_of("Thursday at 3 pm", before).unwrap().item,
        None
    );
    assert_eq!(recalled.source_of("your side soon", before), None);
    assert_eq!(recalled.source_of("the and for", before), None);
    assert_eq!(recalled.source_of("kickoff", before), None);
    assert_eq!(Recalled::default().source_of("Thursday", before), None);
}

#[test]
fn memory_goes_between_the_nearby_text_and_the_typed_text() {
    let now = Instant::now();
    let recent = corpus(now);
    let config = config();
    let before = "Hi Priya, can we confirm the offsite kickoff on";
    let mut snapshot = field(before);
    snapshot.window_title = "Draft".into();
    let recalled = select_recent(&recent, &snapshot, &config, now);
    let request = build(&snapshot, &config, &Primer::default(), &recalled);
    assert!(request.prompt.starts_with(
        "Draft

"
    ));
    assert!(request.prompt.ends_with(
        "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team.

Hi Priya, can we confirm the offsite kickoff"
    ));
    let plain = build(&snapshot, &config, &Primer::default(), &Recalled::default());
    assert_eq!(
        plain.prompt,
        "Draft\n\nHi Priya, can we confirm the offsite kickoff"
    );
    let tight = Config {
        context_tokens: 80,
        max_tokens: 16,
        ..config
    };
    let squeezed = build(&snapshot, &tight, &Primer::default(), &recalled);
    assert_eq!(squeezed.prompt, plain.prompt);
}

fn many(count: usize, make: impl Fn(usize) -> String) -> String {
    (0..count).map(make).collect::<Vec<_>>().join("\n")
}

#[test]
fn shared_common_words_alone_recall_nothing() {
    let now = Instant::now();
    let config = config();
    let rows = [
        (
            "Note one says that the plan goes with option one before the review.\nNote two says that the budget goes with option two before the audit.",
            "I told them that it was fine with what they wanted",
        ),
        (
            "They would like to talk about their plans with everyone this week.\nWe would like to hear about their reasons with some care.",
            "Would they talk about their plans with us",
        ),
    ];
    for (text, before) in rows {
        let mut recent = Recent::default();
        seen(&mut recent, &config, "chrome", "Notes", text, now);
        assert_eq!(
            picked(&recent, before, now),
            Vec::<String>::new(),
            "{before}"
        );
    }
    let mut recent = Recent::default();
    let crowd = many(40, |n| {
        format!("Entry {n} says that the plan goes with option {n} before review {n}.")
    });
    seen(&mut recent, &config, "chrome", "Crowd", &crowd, now);
    assert!(
        picked(
            &recent,
            "I said that it goes with what they asked before review",
            now
        )
        .is_empty()
    );
}

#[test]
fn shared_chinese_particles_alone_recall_nothing() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    let text =
        "这个计划的目的是在下周完成预算的审核工作。\n我们的目标是在月底前把全部的报告交给经理。";
    seen(&mut recent, &config, "chrome", "笔记", text, now);
    assert!(picked(&recent, "他说的话是在开会的时候讲的", now).is_empty());
    assert!(!picked(&recent, "请问预算的审核工作是在下周完成吗", now).is_empty());
}

#[test]
fn a_rare_long_word_must_carry_the_match() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Chat",
        "Priya asked about Dana earlier today in the lobby.\nThe invoice reminder for the offsite catering is due Friday.",
        now,
    );
    assert!(picked(&recent, "Priya asked about Dana", now).is_empty());
    assert!(
        !picked(
            &recent,
            "Did the invoice reminder for the offsite catering",
            now
        )
        .is_empty()
    );
}

#[test]
fn the_source_label_needs_a_distinctive_shared_word() {
    let now = Instant::now();
    let recent = corpus(now);
    let before = "Hi Priya, can we confirm the offsite kickoff on";
    let recalled = select_recent(&recent, &field(before), &config(), now);
    assert_eq!(recalled.source_of("with team", before), None);
    assert_eq!(recalled.source_of("Room B", before), None);
    assert!(recalled.source_of("Thursday", before).is_some());
}

#[test]
fn the_window_key_survives_a_title_that_repeats_the_typed_text() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "notepad",
        "Offsite kickoff - Notepad",
        CALENDAR,
        now,
    );
    let before = "Offsite kickoff\nCan we confirm the offsite kickoff on Thursday";
    let snapshot = FieldSnapshot::from_parts(
        &config,
        crate::FieldParts {
            field_id: 1,
            app: Some("notepad".into()),
            window_title: "Offsite kickoff - Notepad".into(),
            surrounding: Some(crate::Surrounding {
                before: before.into(),
                after: String::new(),
            }),
            has_selection: false,
            is_password: false,
            composing: false,
            private_window: false,
            language: None,
            placement: None,
            style: Default::default(),
            after_color: None,
            nearby: Vec::new(),
        },
    );
    assert!(select_recent(&recent, &snapshot, &config, now).is_empty());
    let mut recall = Recall::default();
    let first = recall.pick(
        (&recent, &Profile::default(), &Memory::default()),
        &snapshot,
        &config,
        now,
    );
    assert!(first.is_empty());
}

#[test]
fn a_capture_that_comes_back_empty_replaces_the_old_text() {
    let now = Instant::now();
    let config = config();
    let mut recent = Recent::default();
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        CALENDAR,
        now,
    );
    seen(
        &mut recent,
        &config,
        "chrome",
        "Calendar - Google Chrome",
        "",
        now,
    );
    assert!(recent.is_empty());
}

#[test]
fn guarded_windows_are_refused_before_any_text_is_read() {
    let config = config();
    assert!(super::may_recall(
        &config,
        "chrome",
        "Calendar - Google Chrome"
    ));
    for title in [
        "Mail (Incognito)",
        "Sign in",
        "Bank - InPrivate",
        "Mozilla Firefox Private Browsing",
    ] {
        assert!(!super::may_recall(&config, "chrome", title), "{title}");
    }
    assert!(!super::may_recall(&config, "1Password", "Vault"));
}

fn label_of(recalled: &Recalled, shown: &str, before: &str) -> Option<String> {
    recalled.source_of(shown, before).map(|source| source.label)
}

fn pick_of(text: &str, distinctive: &[&str]) -> super::recall::Pick {
    super::recall::Pick {
        text: text.to_string(),
        distinctive: distinctive.iter().map(|term| term.to_string()).collect(),
        source: super::recall::Source {
            name: "About you".into(),
            title: String::new(),
        },
        item: None,
        at: None,
    }
}

#[test]
fn a_pick_that_does_not_fit_is_skipped_and_never_credited() {
    let long = "你".repeat(70);
    let recalled = Recalled::new(vec![
        pick_of(&long, &["longterm"]),
        pick_of("My manager is Priya Nair", &["priya", "nair"]),
    ]);
    assert_eq!(
        recalled.lines().collect::<Vec<_>>(),
        ["My manager is Priya Nair"]
    );
    assert_eq!(
        recalled.fit(crate::RECALL_TOKENS),
        ["My manager is Priya Nair"]
    );
    assert_eq!(
        label_of(&recalled, "Priya", "Please ask"),
        Some("from About you".to_string())
    );
    assert_eq!(
        recalled.source_of("Priya", "Please ask").unwrap().item,
        None
    );
    assert_eq!(recalled.source_of("longterm", "Please ask"), None);
}

#[test]
fn a_newer_memory_from_the_same_app_ranks_higher_and_never_by_much() {
    use super::rank::boost;
    let day = 24 * 60 * 60;
    let now = 100 * day;
    let config = config();
    let typing = FieldSnapshot {
        app: "outlook".into(),
        ..field("x")
    };
    let window = |app: &str, noted: Option<u64>| {
        let mut window = Window::remembered(app, "t", "some remembered text here", 0);
        window.noted = noted;
        window
    };
    let fresh_same = boost(&window("outlook", Some(now)), &typing, &config, now);
    let fresh_other = boost(&window("chrome", Some(now)), &typing, &config, now);
    let old_same = boost(
        &window("outlook", Some(now - 30 * day)),
        &typing,
        &config,
        now,
    );
    let old_other = boost(
        &window("chrome", Some(now - 30 * day)),
        &typing,
        &config,
        now,
    );
    assert!(fresh_same > fresh_other && fresh_other > old_other);
    assert!(old_same > old_other);
    assert!(fresh_same <= 1.25 && old_other < 1.01);
    assert_eq!(boost(&window("outlook", None), &typing, &config, now), 1.0);
}
