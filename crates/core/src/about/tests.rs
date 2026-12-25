use std::path::PathBuf;
use std::time::Instant;

use super::{MAX_LINE_CHARS, MAX_LINES, Profile, ProfileStore, SignOff, Tidied};
use crate::apps::TESTED;
use crate::{Config, FieldSnapshot, Memory, PlainVault, Primer, Recall, Recent, build};

fn labelled(recall: &Recall, field: &FieldSnapshot, shown: &str) -> Option<String> {
    recall.source_of(field, shown).map(|source| source.label)
}

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|line| line.to_string()).collect()
}

fn typed(text: &str) -> Vec<String> {
    Tidied::typed(text).lines
}

fn imported(text: &str) -> Vec<String> {
    Tidied::imported(text, &[]).lines
}

#[test]
fn typed_text_is_trimmed_deduplicated_and_kept_in_order() {
    let rows = [
        (
            "I live in Bengaluru\n\n  \nMy manager is Priya",
            lines(&["I live in Bengaluru", "My manager is Priya"]),
        ),
        ("Hi\nhi\nHI ", lines(&["Hi"])),
        ("a  b\na b\r\nA\tB", lines(&["a b"])),
        ("", lines(&[])),
        ("   \n\t\n", lines(&[])),
        ("b\na\nb\nc", lines(&["b", "a", "c"])),
        ("bell\u{7}ed\nok", lines(&["belled", "ok"])),
    ];
    for (text, expected) in rows {
        assert_eq!(typed(text), expected, "{text:?}");
    }
}

#[test]
fn typed_text_is_not_rewritten() {
    assert_eq!(
        typed("- I live in Bengaluru\n1. Manager is Priya\n[2025-03-01] - dated"),
        lines(&[
            "- I live in Bengaluru",
            "1. Manager is Priya",
            "[2025-03-01] - dated"
        ])
    );
}

#[test]
fn overlong_lines_are_left_out_and_counted_never_cut() {
    let long = "x".repeat(MAX_LINE_CHARS + 1);
    let exact = "y".repeat(MAX_LINE_CHARS);
    let tidied = Tidied::typed(&format!("short\n{long}\n{exact}"));
    assert_eq!(tidied.lines, lines(&["short", &exact]));
    assert_eq!((tidied.overlong, tidied.over_limit), (1, 0));
}

#[test]
fn lines_past_the_limit_are_counted_not_kept() {
    let text: String = (0..MAX_LINES + 5).map(|n| format!("fact {n}\n")).collect();
    let tidied = Tidied::typed(&text);
    assert_eq!(tidied.lines.len(), MAX_LINES);
    assert_eq!(tidied.lines[0], "fact 0");
    assert_eq!(tidied.over_limit, 5);
}

#[test]
fn imported_text_loses_fences_dates_bullets_and_numbers() {
    let text = "```\n[2025-03-01] - Lives in Bengaluru\n- Prefers short replies\n* Works at Acme\n\u{2022} Likes tea\n1. Manager is Priya\n2) Uses Windows\n- [2024-12-31] - Old note\n```";
    assert_eq!(
        imported(text),
        lines(&[
            "Lives in Bengaluru",
            "Prefers short replies",
            "Works at Acme",
            "Likes tea",
            "Manager is Priya",
            "Uses Windows",
            "Old note",
        ])
    );
}

#[test]
fn imported_markup_is_only_removed_where_it_is_markup() {
    let rows = [
        ("[note] without separator", "[note] without separator"),
        ("- - nested", "- nested"),
        ("2025 was a good year", "2025 was a good year"),
        ("-5 degrees is cold", "-5 degrees is cold"),
        ("3.5 million users", "3.5 million users"),
        ("```text", ""),
    ];
    for (line, expected) in rows {
        let found = imported(line);
        assert_eq!(
            found.first().map_or("", String::as_str),
            expected,
            "{line:?}"
        );
    }
}

#[test]
fn imported_lines_that_start_with_a_year_or_a_big_number_keep_it() {
    let rows = [
        ("2024. Moved to Berlin", "2024. Moved to Berlin"),
        ("2024) Moved to Berlin", "2024) Moved to Berlin"),
        ("1000. Moved to Berlin", "1000. Moved to Berlin"),
        ("1. Moved to Berlin", "Moved to Berlin"),
        ("2) Moved to Berlin", "Moved to Berlin"),
        ("12. Moved to Berlin", "Moved to Berlin"),
        ("100. Moved to Berlin", "Moved to Berlin"),
        ("0. Moved to Berlin", "Moved to Berlin"),
        ("- 2024. Moved to Berlin", "2024. Moved to Berlin"),
    ];
    for (line, expected) in rows {
        assert_eq!(imported(line), lines(&[expected]), "{line:?}");
    }
}

#[test]
fn imported_lines_that_are_already_saved_are_dropped_and_room_is_respected() {
    let saved = lines(&["Lives in Bengaluru"]);
    let tidied = Tidied::imported("- lives in bengaluru\n- New fact", &saved);
    assert_eq!(tidied.lines, lines(&["New fact"]));
    let full: Vec<String> = (0..MAX_LINES).map(|n| format!("saved {n}")).collect();
    let tidied = Tidied::imported("- one\n- two", &full);
    assert_eq!((tidied.lines.len(), tidied.over_limit), (0, 2));
}

#[test]
fn a_huge_paste_stays_bounded() {
    let text: String = (0..60_000)
        .map(|n| format!("- fact number {n}\n"))
        .collect();
    let tidied = Tidied::imported(&text, &[]);
    assert_eq!(tidied.lines.len(), MAX_LINES);
    assert_eq!(tidied.over_limit, 60_000 - MAX_LINES);
}

fn directory(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pith-about-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_store_round_trips_sets_garbage_aside_and_erases() {
    let dir = directory("store");
    let path = dir.join("about.bin");
    let mut store = ProfileStore::open(path.clone(), Box::new(PlainVault)).unwrap();
    assert!(store.profile().is_empty());
    let (profile, _) = Profile::typed("I live in Bengaluru\nMy manager is Priya");
    store.save(profile).unwrap();
    assert!(!dir.join("about.bin.tmp").exists());
    let reopened = ProfileStore::open(path.clone(), Box::new(PlainVault)).unwrap();
    assert_eq!(
        reopened.profile().lines(),
        lines(&["I live in Bengaluru", "My manager is Priya"])
    );
    std::fs::write(&path, b"not toml at all \xff").unwrap();
    let broken = ProfileStore::open(path.clone(), Box::new(PlainVault)).unwrap();
    assert!(broken.profile().is_empty());
    assert!(dir.join("about.bin.bad").exists());
    std::fs::write(&path, "version = 9\nline = [\"x\"]").unwrap();
    assert!(
        ProfileStore::open(path.clone(), Box::new(PlainVault))
            .unwrap()
            .profile()
            .is_empty()
    );
    let mut store = ProfileStore::open(path.clone(), Box::new(PlainVault)).unwrap();
    store.save(Profile::new(lines(&["a fact"]))).unwrap();
    store.erase().unwrap();
    assert!(!path.exists() && !dir.join("about.bin.bad").exists());
    assert!(store.profile().is_empty());
    store.save(Profile::default()).unwrap();
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

fn config() -> Config {
    Config {
        about_you: true,
        apps: &TESTED,
        ..Config::default()
    }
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

fn picked(profile: &Profile, config: &Config, before: &str) -> Vec<String> {
    let mut recall = Recall::default();
    recall
        .pick(
            (&Recent::default(), profile, &Memory::default()),
            &field(before),
            config,
            Instant::now(),
        )
        .lines()
        .map(str::to_string)
        .collect()
}

fn known() -> Profile {
    Profile::new(lines(&[
        "My manager is Priya Nair",
        "I live in Bengaluru",
        "I work at Harbor Studio as a product designer",
        "Sign-off: Thanks, Kunal",
    ]))
}

#[test]
fn a_matching_profile_line_is_recalled_and_unrelated_typing_recalls_nothing() {
    let profile = known();
    let found = picked(
        &profile,
        &config(),
        "Please ask my manager Priya about the offsite and",
    );
    assert_eq!(found, lines(&["My manager is Priya Nair"]));
    for before in [
        "Are you around this week? Would be good to catch up and",
        "the is at of and",
        "",
    ] {
        assert!(picked(&profile, &config(), before).is_empty(), "{before:?}");
    }
}

#[test]
fn the_profile_is_used_only_when_about_you_is_on_and_nothing_leaves_this_pc() {
    let profile = known();
    let before = "Please ask my manager Priya about the offsite and";
    let off = [
        Config {
            about_you: false,
            ..config()
        },
        Config {
            enabled: false,
            ..config()
        },
        Config {
            remote_url: Some("https://example.com".into()),
            ..config()
        },
    ];
    for config in off {
        assert!(picked(&profile, &config, before).is_empty());
    }
}

#[test]
fn password_fields_and_blocked_apps_recall_nothing() {
    let profile = known();
    let before = "Please ask my manager Priya about the offsite and";
    let mut recall = Recall::default();
    let password = FieldSnapshot {
        is_password: true,
        ..field(before)
    };
    let blocked_config = Config {
        blocked_apps: vec!["notepad".into()],
        ..config()
    };
    for (snapshot, config) in [(password, config()), (field(before), blocked_config)] {
        let recalled = recall.pick(
            (&Recent::default(), &profile, &Memory::default()),
            &snapshot,
            &config,
            Instant::now(),
        );
        assert!(recalled.is_empty());
    }
}

#[test]
fn recent_windows_never_leak_when_only_about_you_is_on() {
    let now = Instant::now();
    let mut recent = Recent::default();
    let only_recent = Config {
        recent_work: true,
        about_you: false,
        ..config()
    };
    recent.see(
        crate::Glimpse {
            app: "chrome".into(),
            title: "Calendar - Google Chrome".into(),
            text: "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team."
                .into(),
            at: now,
            window: 0,
        },
        &only_recent,
    );
    assert!(!recent.is_empty());
    let mut recall = Recall::default();
    let before = "Hi Priya, can we confirm the offsite kickoff on";
    let recalled = recall.pick(
        (&recent, &known(), &Memory::default()),
        &field(before),
        &config(),
        now,
    );
    assert!(recalled.is_empty());
    let recalled = recall.pick(
        (&recent, &known(), &Memory::default()),
        &field(before),
        &only_recent,
        now,
    );
    assert!(!recalled.is_empty());
}

#[test]
fn a_profile_line_names_its_source_and_goes_between_the_title_and_the_typed_text() {
    let profile = known();
    let before = "Please ask my manager Priya about the offsite and";
    let mut recall = Recall::default();
    let snapshot = field(before);
    let recalled = recall.pick(
        (&Recent::default(), &profile, &Memory::default()),
        &snapshot,
        &config(),
        Instant::now(),
    );
    assert_eq!(
        labelled(&recall, &snapshot, " Nair"),
        Some("from About you".to_string())
    );
    assert_eq!(recall.source_of(&snapshot, " the team"), None);
    let request = build(&snapshot, &config(), &Primer::default(), &recalled);
    assert_eq!(
        request.prompt,
        "Draft\n\nMy manager is Priya Nair\n\nPlease ask my manager Priya about the offsite"
    );
}

#[test]
fn with_nothing_relevant_the_prompt_is_the_same_as_without_a_profile() {
    let snapshot = field("Are you around this week? Would be good to catch up and");
    let mut recall = Recall::default();
    let with = recall.pick(
        (&Recent::default(), &known(), &Memory::default()),
        &snapshot,
        &config(),
        Instant::now(),
    );
    let none = Recalled::default();
    assert_eq!(
        build(&snapshot, &config(), &Primer::default(), &with),
        build(&snapshot, &config(), &Primer::default(), &none)
    );
}

#[test]
fn a_full_profile_never_overflows_the_recall_budget() {
    let lines: Vec<String> = (0..MAX_LINES)
        .map(|n| {
            format!(
                "My manager number {n} is Priya{n} Nairobi{n} {}",
                "x".repeat(100)
            )
        })
        .collect();
    let profile = Profile::new(lines);
    let snapshot = field("Please ask my manager Priya about the offsite and");
    let mut recall = Recall::default();
    let recalled = recall.pick(
        (&Recent::default(), &profile, &Memory::default()),
        &snapshot,
        &config(),
        Instant::now(),
    );
    let request = build(&snapshot, &config(), &Primer::default(), &recalled);
    let block: usize = request
        .prompt
        .split("\n\n")
        .skip(1)
        .take(1)
        .map(crate::estimate_tokens)
        .sum();
    assert!(block <= crate::RECALL_TOKENS, "{block}");
}

#[test]
fn the_sign_off_rule_offers_the_saved_name_after_a_closing() {
    let profile = known();
    let body = "Hi Priya, the contract looks good and I will sign it on Friday.\n\n";
    let rows = [
        (format!("{body}Thanks,"), Some("Thanks,\nKunal")),
        (format!("{body}Thanks,\n"), Some("Thanks,\nKunal")),
        (format!("{body}Thanks,\nKu"), Some("Thanks,\nKunal")),
        (format!("{body}thanks,\nkun"), Some("thanks,\nKunal")),
        (format!("{body}Regards,\n"), Some("Regards,\nKunal")),
        (
            format!("{body}Cordialement,\nKu"),
            Some("Cordialement,\nKunal"),
        ),
        (
            format!("{body}Liebe Gr\u{fc}\u{df}e,\n"),
            Some("Liebe Gr\u{fc}\u{df}e,\nKunal"),
        ),
        (format!("{body}all the best,"), Some("all the best,\nKunal")),
        (format!("{body}Un saludo,\nk"), Some("Un saludo,\nKunal")),
        (format!("{body}Cordialement"), None),
        (format!("{body}All the best for Friday,"), None),
        (format!("{body}Thanks!"), None),
        (format!("{body}Thanks"), None),
        (format!("{body}Thanks,\nPri"), None),
        (format!("{body}Thanks,\nKunal and more"), None),
        (format!("{body}Thanks for the help,"), None),
        ("Hope that helps. Thanks,".to_string(), None),
        ("Thanks,".to_string(), None),
        ("Thanks,\n".to_string(), None),
        ("\n\nThanks,\n".to_string(), None),
    ];
    for (before, expected) in rows {
        let found = profile
            .sign_off_for(&before)
            .map(|sign_off| sign_off.example());
        assert_eq!(found.as_deref(), expected, "{before:?}");
    }
}

#[test]
fn the_sign_off_rule_needs_a_saved_sign_off_and_prefers_the_same_closing() {
    let before = "Hello there, thanks for the update on the plan.\n\nBest,\n";
    assert!(
        Profile::new(lines(&["I live in Bengaluru"]))
            .sign_off_for(before)
            .is_none()
    );
    let two = Profile::new(lines(&[
        "Sign-off: Thanks, Kunal",
        "sign off: Best, Kunal R",
    ]));
    assert_eq!(
        two.sign_off_for(before).unwrap().example(),
        "Best,\nKunal R"
    );
    let quoted = Profile::new(lines(&["I sign off with \"Cheers, Kunal\""]));
    assert_eq!(
        quoted.sign_off_for(before).unwrap().example(),
        "Best,\nKunal"
    );
}

#[test]
fn the_sign_off_rule_puts_the_example_in_the_prompt_and_names_the_source() {
    let profile = known();
    let before = "Hi Priya, the contract looks good and I will sign it on Friday.\n\nThanks,\n";
    let snapshot = field(before);
    let mut recall = Recall::default();
    let recalled = recall.pick(
        (&Recent::default(), &profile, &Memory::default()),
        &snapshot,
        &config(),
        Instant::now(),
    );
    assert_eq!(recalled.lines().collect::<Vec<_>>(), ["Thanks,\nKunal"]);
    assert_eq!(
        labelled(&recall, &snapshot, "Kunal"),
        Some("from About you".to_string())
    );
    let request = build(&snapshot, &config(), &Primer::default(), &recalled);
    assert!(
        request.prompt.contains("\n\nThanks,\nKunal\n\nHi Priya"),
        "{}",
        request.prompt
    );
    let off = Config {
        about_you: false,
        ..config()
    };
    assert!(picked(&profile, &off, before).is_empty());
}

#[test]
fn sign_off_lines_are_read_from_the_profile_and_written_back_the_same_way() {
    let sign_off = SignOff::new("Best regards", "Kunal Roy").unwrap();
    assert_eq!(sign_off.line(), "Sign-off: Best regards, Kunal Roy");
    assert_eq!(SignOff::from_line(&sign_off.line()), Some(sign_off));
    let french = SignOff::from_line("Sign-off: Cordialement, Marie").unwrap();
    assert_eq!(french.line(), "Sign-off: Cordialement, Marie");
    for line in [
        "Sign-off: hello, Kunal",
        "Sign-off: Cordialement Marie",
        "Sign-off: Thanks for the help, Kunal",
        "Sign-off: Thanks, kunal",
        "Sign-off: Thanks,",
        "Sign-off: Thanks, A B C D",
        "Thanks, Kunal",
        "My name is Kunal",
    ] {
        assert_eq!(SignOff::from_line(line), None, "{line:?}");
    }
}

#[test]
fn a_trailing_period_is_not_part_of_the_name() {
    let rows = [
        ("Kunal.", Some("Kunal")),
        ("Kunal Roy.", Some("Kunal Roy")),
        ("Kunal..", Some("Kunal")),
        ("Mary-Jane.", Some("Mary-Jane")),
        ("O'Brien.", Some("O'Brien")),
        ("Kunal", Some("Kunal")),
        ("Kunal R.", Some("Kunal R.")),
        ("J.R.", Some("J.R.")),
        ("Kunal. R", Some("Kunal. R")),
        (".", None),
        ("", None),
    ];
    for (name, expected) in rows {
        let found = SignOff::new("Thanks", name).map(|sign_off| sign_off.name);
        assert_eq!(found.as_deref(), expected, "{name:?}");
    }
}

#[test]
fn a_saved_name_with_a_period_still_completes_and_matches_the_plain_name() {
    let dotted = SignOff::from_line("Sign-off: Thanks, Kunal.").unwrap();
    assert_eq!(dotted.line(), "Sign-off: Thanks, Kunal");
    assert!(dotted.same_as(&SignOff::new("thanks", "Kunal").unwrap()));
    let profile = Profile::new(lines(&["Sign-off: Thanks, Kunal."]));
    let before = "Hi Priya, the contract looks good and I will sign it on Friday.

Thanks,
";
    assert_eq!(
        profile.sign_off_for(before).unwrap().example(),
        "Thanks,
Kunal"
    );
    assert!(profile.has_sign_off(&SignOff::new("Thanks", "Kunal").unwrap()));
}

#[test]
fn a_fact_made_of_short_words_is_recalled_only_when_all_of_it_is_matched() {
    let mut facts = known().lines().to_vec();
    facts.extend(lines(&[
        "I live in Pune",
        "I drink green tea",
        "I stay in this house with Rex",
    ]));
    let profile = Profile::new(facts);
    let rows = [
        (
            "After the call I will head home to Pune, where I live and",
            lines(&["I live in Pune"]),
        ),
        (
            "Could you grab me some green tea, I drink it every morning and",
            lines(&["I drink green tea"]),
        ),
        ("After the call I will head home to Pune and", lines(&[])),
        ("Please come with this", lines(&[])),
        (
            "Please stay with this crowd while I travel far away and",
            lines(&[]),
        ),
        (
            "We stay in this house with Rex when it rains and",
            lines(&["I stay in this house with Rex"]),
        ),
        (
            "Are you around this week? Would be good to catch up and",
            lines(&[]),
        ),
        (
            "I asked my manager whether the offsite budget was approved and he said finance would confirm it on Monday, so we should wait before booking anything.",
            lines(&[]),
        ),
        (
            "Our new office opens in Bengaluru next spring, with room for about two hundred people and a large floor for the design and research teams.",
            lines(&[]),
        ),
        (
            "Please ask my manager Priya about the offsite and",
            lines(&["My manager is Priya Nair"]),
        ),
    ];
    for (before, expected) in rows {
        assert_eq!(picked(&profile, &config(), before), expected, "{before:?}");
    }
}

#[test]
fn remembered_notes_made_of_short_words_keep_the_stricter_gate() {
    let item = crate::memory::Item {
        kind: crate::memory::Kind::Wrote,
        text: "Lars rode over Oslo with Maja then took Nils home".into(),
        app: "outlook".into(),
        title: String::new(),
        full_title: String::new(),
        at: crate::memory::unix_now(),
    };
    let memory = Memory::default().sync(&[item]);
    let config = Config {
        long_memory: true,
        ..config()
    };
    let mut recall = Recall::default();
    let before = "Did Lars ride over Oslo with Maja then take Nils home and";
    let recalled = recall.pick(
        (&Recent::default(), &Profile::default(), &memory),
        &field(before),
        &config,
        Instant::now(),
    );
    assert!(recalled.is_empty());
}

#[test]
fn a_remembered_note_names_its_source_only_for_long_words() {
    let item = crate::memory::Item {
        kind: crate::memory::Kind::Wrote,
        text: "Nils paid the Lisbon hotel for Monday morning at reception".into(),
        app: "outlook".into(),
        title: String::new(),
        full_title: String::new(),
        at: crate::memory::unix_now(),
    };
    let memory = Memory::default().sync(&[item]);
    let config = Config {
        long_memory: true,
        ..config()
    };
    let snapshot = field("Remind me about the Lisbon hotel for Monday morning and who");
    let mut recall = Recall::default();
    let recalled = recall.pick(
        (&Recent::default(), &Profile::default(), &memory),
        &snapshot,
        &config,
        Instant::now(),
    );
    assert!(!recalled.is_empty());
    assert_eq!(
        labelled(&recall, &snapshot, " reception"),
        Some("from Outlook".to_string())
    );
    assert_eq!(recall.source_of(&snapshot, " Nils"), None);
}

use crate::Recalled;
