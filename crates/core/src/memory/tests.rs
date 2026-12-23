use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use super::store::is_store_file;
use super::{
    Embed, Item, Kind, MAX_BYTES, MAX_ITEMS, Memory, MemoryStore, Note, RETENTION,
    SAVED_PER_WINDOW, age_text, export_json, matches_query,
};
use crate::apps::TESTED;
use crate::{Attribution, Config, FieldSnapshot, PlainVault, Profile, Recall, Recent, Remembered};

const DAY: u64 = 24 * 60 * 60;
fn now() -> u64 {
    static AT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *AT.get_or_init(super::unix_now)
}

const FLIGHT: &str = "My flight to Lisbon departs on Monday at a quarter to nine.";
const CATERING: &str = "The catering quote for thirty people came to a fair price.";
const TRIP_QUERY: &str = "Before the trip I still need to check the travel plan and then";

struct Topics;

impl Embed for Topics {
    fn embed(&self, text: &str) -> Vec<f32> {
        let groups: [&[&str]; 2] = [
            &["flight", "trip", "travel", "lisbon", "departs"],
            &["catering", "lunch", "quote", "dinner"],
        ];
        let lowered = text.to_lowercase();
        let mut vector: Vec<f32> = groups
            .iter()
            .map(|words| {
                lowered
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|word| words.contains(word))
                    .count() as f32
            })
            .collect();
        let length = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
        if length > 0.0 {
            vector.iter_mut().for_each(|x| *x /= length);
        }
        vector
    }
}

fn note(kind: Kind, text: &str, app: &str, title: &str) -> Note {
    Note {
        kind,
        text: text.into(),
        app: app.into(),
        title: title.into(),
        full_title: String::new(),
    }
}

fn wrote(text: &str) -> Note {
    note(Kind::Wrote, text, "outlook", "Re: Q3 offsite")
}

fn item(text: &str, at: u64) -> Item {
    wrote(text).at(at)
}

struct Directory(PathBuf);

impl std::ops::Deref for Directory {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn directory(name: &str) -> Directory {
    let dir = std::env::temp_dir().join(format!("pith-memory-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Directory(dir)
}

fn open(path: &std::path::Path, now: u64) -> MemoryStore {
    MemoryStore::open(path.to_path_buf(), Box::new(PlainVault), now).unwrap()
}

fn config() -> Config {
    Config {
        long_memory: true,
        memory_meaning: true,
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

fn picked(memory: &Memory, config: &Config, before: &str) -> Vec<String> {
    Recall::default()
        .pick(
            (&Recent::default(), &Profile::default(), memory),
            &field(before),
            config,
            Instant::now(),
        )
        .lines()
        .map(str::to_string)
        .collect()
}

fn memory_of(texts: &[&str], embedder: bool) -> Memory {
    let items: Vec<Item> = texts.iter().map(|text| item(text, now())).collect();
    let embedder: Option<Arc<dyn Embed>> = embedder.then(|| Arc::new(Topics) as Arc<dyn Embed>);
    Memory::new(embedder).sync(&items)
}

#[test]
fn the_store_round_trips_sets_garbage_aside_and_erases() {
    let dir = directory("store");
    let path = dir.join("memory.bin");
    let mut store = open(&path, now());
    assert!(store.items().is_empty());
    assert!(store.add(vec![wrote(FLIGHT)], now()));
    store.flush().unwrap();
    assert!(!dir.join("memory.bin.tmp").exists());
    assert_eq!(open(&path, now()).items(), [item(FLIGHT, now())]);
    std::fs::write(&path, b"not toml at all \xff").unwrap();
    assert!(open(&path, now()).items().is_empty());
    assert!(dir.join("memory.bin.bad").exists());
    std::fs::write(&path, "version = 9\nitem = []").unwrap();
    assert!(open(&path, now()).items().is_empty());
    let mut store = open(&path, now());
    store.add(vec![wrote(FLIGHT)], now());
    store.flush().unwrap();
    store.erase().unwrap();
    assert!(!path.exists() && !dir.join("memory.bin.bad").exists());
    assert!(store.items().is_empty());
    store.flush().unwrap();
    assert!(!path.exists());
}

#[test]
fn a_repeated_sentence_is_kept_once_and_moves_to_the_newest_place() {
    let dir = directory("dup");
    let mut store = open(&dir.join("m.bin"), now());
    store.add(vec![wrote(FLIGHT), wrote(CATERING)], now());
    store.add(
        vec![wrote(&format!("  {}!! ", FLIGHT.to_uppercase()))],
        now() + 1,
    );
    let texts: Vec<&str> = store.items().iter().map(|i| i.text.as_str()).collect();
    assert_eq!(
        texts,
        [CATERING, format!("  {}!! ", FLIGHT.to_uppercase()).as_str()]
    );
}

#[test]
fn a_seen_note_never_replaces_a_written_one_and_each_window_keeps_a_few() {
    let dir = directory("saw");
    let mut store = open(&dir.join("m.bin"), now());
    store.add(vec![wrote(FLIGHT)], now());
    let seen = note(Kind::Saw, FLIGHT, "chrome", "Flights");
    assert!(!store.add(vec![seen], now() + 1));
    assert_eq!(store.items()[0].kind, Kind::Wrote);
    let many: Vec<Note> = (0..SAVED_PER_WINDOW + 3)
        .map(|n| {
            note(
                Kind::Saw,
                &format!("Seen line number {n} here"),
                "chrome",
                "Docs",
            )
        })
        .collect();
    store.add(many, now() + 2);
    let kept = store.items().iter().filter(|i| i.kind == Kind::Saw).count();
    assert_eq!(kept, SAVED_PER_WINDOW);
    assert!(store.items().iter().any(|i| i.text.ends_with("7 here")));
}

#[test]
fn items_older_than_the_retention_are_dropped_on_open() {
    let dir = directory("age");
    let path = dir.join("m.bin");
    let mut store = open(&path, now());
    store.add(vec![wrote(FLIGHT)], now() - RETENTION.as_secs() - 1);
    store.add(vec![wrote(CATERING)], now() - RETENTION.as_secs());
    store.flush().unwrap();
    assert_eq!(open(&path, now()).items().len(), 1);
    assert_eq!(open(&path, now()).items()[0].text, CATERING);
}

#[test]
fn the_item_and_byte_limits_keep_the_newest() {
    let dir = directory("cap");
    let mut store = open(&dir.join("m.bin"), now());
    let notes: Vec<Note> = (0..MAX_ITEMS + 1)
        .map(|n| wrote(&format!("Sentence number {n} that I wrote today")))
        .collect();
    store.add(notes, now());
    assert_eq!(store.items().len(), MAX_ITEMS);
    assert!(store.items()[0].text.contains("number 1 "));
    let long = "x".repeat(MAX_BYTES / 4);
    let big: Vec<Note> = (0..6).map(|n| wrote(&format!("{long}{n}"))).collect();
    store.add(big, now() + 1);
    let bytes: usize = store.items().iter().map(Item::bytes).sum();
    assert!(bytes <= MAX_BYTES);
    assert!(store.items().last().unwrap().text.ends_with('5'));
}

#[test]
fn forgetting_one_item_blocked_apps_and_everything_write_at_once() {
    let dir = directory("forget");
    let path = dir.join("m.bin");
    let mut store = open(&path, now());
    store.add(
        vec![
            wrote(FLIGHT),
            wrote(CATERING),
            note(
                Kind::Wrote,
                "I wrote this in the bank app today",
                "bank",
                "",
            ),
        ],
        now(),
    );
    assert!(store.forget(&FLIGHT.to_uppercase(), now()).unwrap());
    assert!(!store.forget("never saved", now()).unwrap());
    assert_eq!(open(&path, now()).items().len(), 2);
    let blocked = Config {
        blocked_apps: vec!["bank".into()],
        ..config()
    };
    assert!(store.forget_excluded(&blocked).unwrap());
    assert_eq!(open(&path, now()).items(), [item(CATERING, now())]);
}

#[test]
fn ages_and_search_terms_read_plainly() {
    for (seconds, expected) in [
        (5, "just now"),
        (60, "1 minute ago"),
        (7_200, "2 hours ago"),
        (DAY + 5, "yesterday"),
        (3 * DAY, "3 days ago"),
    ] {
        assert_eq!(age_text(now(), now() - seconds), expected);
    }
    assert_eq!(age_text(now(), now() + 10), "just now");
    let fields = ["Send the Budget", "outlook", "Re: Q3 offsite"];
    for (query, found) in [
        ("", true),
        ("budget", true),
        ("BUDGET offsite", true),
        ("budget lisbon", false),
        ("__proto__", false),
        ("  ", true),
    ] {
        assert_eq!(matches_query(query, &fields), found, "{query:?}");
    }
}

#[test]
fn syncing_reuses_what_it_already_has() {
    let first = memory_of(&[FLIGHT, CATERING], true);
    let items: Vec<Item> = [FLIGHT, CATERING, "A brand new sentence to remember"]
        .iter()
        .map(|text| item(text, now()))
        .collect();
    let next = first.sync(&items);
    assert_eq!(next.len(), 3);
    assert!(next.has_embedder());
    assert_eq!(first.sync(&items[..2]), first);
}

#[test]
fn a_memory_that_shares_meaning_but_no_words_is_found_by_the_vector_list() {
    let with = memory_of(&[FLIGHT, CATERING], true);
    assert_eq!(picked(&with, &config(), TRIP_QUERY), [FLIGHT.to_string()]);
    let without = memory_of(&[FLIGHT, CATERING], false);
    assert!(picked(&without, &config(), TRIP_QUERY).is_empty());
    let lexical_only = Config {
        memory_meaning: false,
        ..config()
    };
    assert!(picked(&with, &lexical_only, TRIP_QUERY).is_empty());
}

#[test]
fn text_in_another_script_never_goes_through_the_english_model() {
    let hindi = "मेरी उड़ान सोमवार सुबह लिस्बन के लिए रवाना होती है";
    let memory = memory_of(&[hindi], true);
    assert!(memory.embed("मेरी यात्रा की योजना क्या है आज सुबह").is_none());
    let before = "मेरी उड़ान सोमवार को कितने बजे लिस्बन के लिए रवाना होती है";
    assert_eq!(picked(&memory, &config(), before), [hindi.to_string()]);
}

#[test]
fn a_memory_that_shares_words_is_found_without_the_model() {
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    let without = memory_of(&[FLIGHT, CATERING], false);
    assert_eq!(picked(&without, &config(), before), [FLIGHT.to_string()]);
    let with = memory_of(&[FLIGHT, CATERING], true);
    assert_eq!(picked(&with, &config(), before)[0], FLIGHT);
}

#[test]
fn the_switch_and_the_server_decide_whether_memory_is_used() {
    let memory = memory_of(&[FLIGHT, CATERING], true);
    let off = Config {
        long_memory: false,
        ..config()
    };
    let remote = Config {
        remote_url: Some("https://example.com/v1".into()),
        ..config()
    };
    let paused = Config {
        enabled: false,
        ..config()
    };
    for config in [off, remote, paused] {
        assert!(picked(&memory, &config, TRIP_QUERY).is_empty());
    }
}

#[test]
fn memory_from_the_window_being_written_in_or_already_in_the_box_is_skipped() {
    let own = Item {
        kind: Kind::Wrote,
        text: FLIGHT.into(),
        app: "notepad".into(),
        title: "Draft".into(),
        full_title: String::new(),
        at: now(),
    };
    let memory = Memory::new(Some(Arc::new(Topics))).sync(&[own]);
    assert!(picked(&memory, &config(), TRIP_QUERY).is_empty());
    let echoed = format!("{FLIGHT} Before the trip I still need to check the travel plan");
    let memory = memory_of(&[FLIGHT], true);
    assert!(picked(&memory, &config(), &echoed).is_empty());
}

#[test]
fn short_text_and_an_empty_memory_pick_nothing() {
    let memory = memory_of(&[FLIGHT], true);
    assert!(picked(&memory, &config(), "trip").is_empty());
    assert!(picked(&Memory::default(), &config(), TRIP_QUERY).is_empty());
}

#[test]
fn a_far_away_memory_stays_out_so_control_text_is_untouched() {
    let memory = memory_of(&[CATERING], true);
    assert!(picked(&memory, &config(), TRIP_QUERY).is_empty());
}

#[test]
fn a_remembered_sentence_needs_four_shared_words_where_recent_work_needs_two() {
    let memory = memory_of(&[FLIGHT, CATERING], false);
    let three = "Which gate does the Lisbon flight departs from and who is going";
    let four = "Which gate does the Lisbon flight departs from on Monday at";
    assert!(picked(&memory, &config(), three).is_empty());
    assert_eq!(picked(&memory, &config(), four), [FLIGHT.to_string()]);
}

#[test]
fn a_deleted_seen_note_does_not_come_back_but_a_retyped_sentence_does() {
    let dir = directory("gone");
    let path = dir.join("m.bin");
    let seen = || note(Kind::Saw, FLIGHT, "chrome", "Flights");
    let mut store = open(&path, now());
    assert!(store.add(vec![seen()], now()));
    assert!(store.forget(FLIGHT, now()).unwrap());
    assert!(!store.add(vec![seen()], now() + 1));
    assert!(store.items().is_empty());
    let mut reopened = open(&path, now() + 2);
    assert!(!reopened.add(vec![seen()], now() + 2));
    assert!(reopened.add(vec![wrote(FLIGHT)], now() + 3));
    let later = now() + RETENTION.as_secs() + 1;
    let mut expired = open(&path, later);
    assert!(expired.add(vec![seen()], later));
    expired.erase().unwrap();
    assert!(expired.add(vec![seen()], later));
}

const FRIDAY: &str = "The vendor contract renewal for the Hyderabad office is due on Friday.";
const MONDAY: &str = "The vendor contract renewal for the Hyderabad office is due on Monday.";
const RENEWAL_QUERY: &str =
    "Can you check whether the vendor contract renewal for the Hyderabad office is due";

fn wrote_in(text: &str, app: &str, title: &str) -> Item {
    note(Kind::Wrote, text, app, title).at(now())
}

fn picked_in(memory: &Memory, app: &str, title: &str, before: &str) -> Vec<String> {
    let field = FieldSnapshot {
        app: app.into(),
        window_title: title.into(),
        window_key: title.into(),
        ..field(before)
    };
    Recall::default()
        .pick(
            (&Recent::default(), &Profile::default(), memory),
            &field,
            &config(),
            Instant::now(),
        )
        .lines()
        .map(str::to_string)
        .collect()
}

fn with_filler(items: Vec<Item>) -> Memory {
    let filler = (0..40).map(|i| {
        wrote_in(
            &format!("Gardening notes for the balcony plants, batch {i}."),
            "notes",
            "Garden",
        )
    });
    Memory::default().sync(&filler.chain(items).collect::<Vec<_>>())
}

#[test]
fn memory_from_one_app_is_used_while_writing_in_any_other() {
    let memory = memory_of(&[FLIGHT, CATERING], false);
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    for app in ["notepad", "ms-teams", "chrome", "discord", "winword"] {
        assert_eq!(picked_in(&memory, app, "Draft", before), [FLIGHT], "{app}");
    }
}

#[test]
fn between_two_equally_good_memories_the_one_from_the_same_app_comes_first() {
    let memory = with_filler(vec![
        wrote_in(FRIDAY, "outlook", "Re: vendors"),
        wrote_in(MONDAY, "chrome", "Vendor portal"),
    ]);
    for (app, first) in [
        ("outlook", FRIDAY),
        ("OUTLOOK.EXE", FRIDAY),
        (r"C:\Program Files\Microsoft Office\OUTLOOK.EXE", FRIDAY),
        ("chrome", MONDAY),
        ("chrome.exe", MONDAY),
    ] {
        let picks = picked_in(&memory, app, "Draft", RENEWAL_QUERY);
        assert_eq!(
            picks.first().map(String::as_str),
            Some(first),
            "{app}: {picks:?}"
        );
    }
}

#[test]
fn memory_from_another_window_of_the_same_app_is_used_but_not_from_this_one() {
    let memory = Memory::default().sync(&[wrote_in(FLIGHT, "notepad", "Trip plan")]);
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    assert_eq!(
        picked_in(&memory, "notepad", "Packing list", before),
        [FLIGHT]
    );
    assert!(picked_in(&memory, "notepad", "Trip plan", before).is_empty());
}

fn picked_under(memory: &Memory, config: &Config, app: &str, before: &str) -> Vec<String> {
    let field = FieldSnapshot {
        app: app.into(),
        ..field(before)
    };
    Recall::default()
        .pick(
            (&Recent::default(), &Profile::default(), memory),
            &field,
            config,
            Instant::now(),
        )
        .lines()
        .map(str::to_string)
        .collect()
}

fn unused_in(apps: &[&str]) -> Config {
    Config {
        memory_unused_apps: apps.iter().map(|app| app.to_string()).collect(),
        ..config()
    }
}

#[test]
fn no_memory_is_used_while_writing_in_an_app_marked_not_to_use_it() {
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    for meaning in [false, true] {
        let memory = memory_of(&[FLIGHT, CATERING], meaning);
        let wanted = |listed: &[&str], app: &str| {
            let config = Config {
                memory_meaning: meaning,
                ..unused_in(listed)
            };
            picked_under(&memory, &config, app, before)
        };
        for app in [
            "notepad",
            "NOTEPAD.EXE",
            r"C:\Windows\notepad.exe",
            "Notepad",
        ] {
            assert!(wanted(&["notepad"], app).is_empty(), "{meaning} {app}");
        }
        for (listed, app) in [
            (vec![], "notepad"),
            (vec!["chrome"], "notepad"),
            (vec!["note"], "notepad"),
            (vec!["notepad"], "notepad-plus"),
            (vec!["__proto__", "constructor"], "notepad"),
        ] {
            assert_eq!(wanted(&listed, app), [FLIGHT], "{meaning} {listed:?} {app}");
        }
    }
}

#[test]
fn the_meaning_search_also_stays_out_of_an_app_marked_not_to_use_memory() {
    let memory = memory_of(&[FLIGHT, CATERING], true);
    assert_eq!(
        picked_under(&memory, &config(), "notepad", TRIP_QUERY),
        [FLIGHT]
    );
    assert!(picked_under(&memory, &unused_in(&["notepad"]), "notepad", TRIP_QUERY).is_empty());
}

#[test]
fn memory_saved_from_an_app_still_helps_in_other_apps_when_that_app_does_not_use_it() {
    let memory = Memory::default().sync(&[wrote_in(FLIGHT, "outlook", "Re: trip")]);
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    let config = unused_in(&["outlook"]);
    assert_eq!(picked_under(&memory, &config, "notepad", before), [FLIGHT]);
    assert!(picked_under(&memory, &config, "outlook", before).is_empty());
}

#[test]
fn the_use_choice_never_adds_what_the_switch_server_and_blocks_already_refuse() {
    let memory = memory_of(&[FLIGHT], false);
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    let off = Config {
        long_memory: false,
        ..unused_in(&[])
    };
    let remote = Config {
        remote_url: Some("https://example.com/v1".into()),
        ..unused_in(&[])
    };
    let blocked = Config {
        blocked_apps: vec!["notepad".into()],
        ..unused_in(&[])
    };
    for config in [off, remote, blocked] {
        assert!(picked_under(&memory, &config, "notepad", before).is_empty());
    }
}

#[test]
fn an_app_that_does_not_use_memory_is_still_remembered_from_and_only_removing_forgets() {
    let dir = directory("unused");
    let mut store = open(&dir.join("m.bin"), now());
    store.add(vec![wrote(FLIGHT)], now());
    let unused = unused_in(&["outlook"]);
    assert!(unused.remembers("outlook"));
    assert!(!store.forget_excluded(&unused).unwrap());
    assert_eq!(store.items().len(), 1);
    let both = Config {
        memory_skip_apps: vec!["outlook".into()],
        ..unused
    };
    assert!(store.forget_excluded(&both).unwrap());
    assert!(store.items().is_empty());
}

#[test]
fn the_stores_own_files_are_refused_as_an_export_target_however_they_are_spelled() {
    let dir = directory("own-files");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let store = dir.join("memory.bin");
    std::fs::write(&store, b"x").unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    for target in [
        store.clone(),
        dir.join(".").join("memory.bin"),
        dir.join("sub").join("..").join("memory.bin"),
        dir.join("memory.bin.bad"),
        dir.join("memory.bin.tmp"),
        dir.join("sub").join("..").join("memory.bin.bad"),
    ] {
        assert!(is_store_file(&store, &target), "{target:?}");
    }
    let upper = dir.join("MEMORY.BIN");
    assert_eq!(
        is_store_file(&store, &upper),
        cfg!(any(windows, target_os = "macos"))
    );
    let upper_new = dir.join("Memory.Bin.Bad");
    assert_eq!(
        is_store_file(&store, &upper_new),
        cfg!(any(windows, target_os = "macos"))
    );
}

#[test]
fn other_files_are_fine_to_export_to_including_ones_that_do_not_exist_yet() {
    let dir = directory("other-files");
    std::fs::create_dir_all(dir.join("other")).unwrap();
    let store = dir.join("memory.bin");
    std::fs::write(&store, b"x").unwrap();
    for target in [
        dir.join("pith-memory.json"),
        dir.join("memory.bin.json"),
        dir.join("memory.binx"),
        dir.join("other").join("memory.bin"),
        dir.join("missing-folder").join("memory.bin"),
        dir.join("memory"),
        PathBuf::new(),
    ] {
        assert!(!is_store_file(&store, &target), "{target:?}");
    }
}

#[test]
fn the_store_knows_its_own_files_before_it_has_written_any() {
    let dir = directory("own-new");
    std::fs::create_dir_all(&*dir).unwrap();
    let store = open(&dir.join("memory.bin"), now());
    assert!(store.owns(&dir.join("memory.bin")));
    assert!(store.owns(&dir.join("memory.bin.bad")));
    assert!(!store.owns(&dir.join("memory.json")));
}

fn exported(items: &[Item]) -> serde_json::Value {
    serde_json::from_str(&export_json(items).unwrap()).unwrap()
}

fn at(seconds: u64) -> Item {
    item(FLIGHT, seconds)
}

#[test]
fn an_export_lists_every_item_with_its_kind_app_window_and_utc_time() {
    let seen = note(Kind::Saw, CATERING, "chrome", "Quote - Google Chrome").at(86_400 + 3_661);
    let items = [item(FLIGHT, 0), seen];
    assert_eq!(
        exported(&items),
        serde_json::json!([
            {
                "kind": "wrote",
                "text": FLIGHT,
                "app": "outlook",
                "title": "Re: Q3 offsite",
                "time": "1970-01-01T00:00:00Z"
            },
            {
                "kind": "saw",
                "text": CATERING,
                "app": "chrome",
                "title": "Quote - Google Chrome",
                "time": "1970-01-02T01:01:01Z"
            }
        ])
    );
}

#[test]
fn an_empty_memory_exports_an_empty_list() {
    assert_eq!(exported(&[]), serde_json::json!([]));
}

#[test]
fn export_times_are_right_on_leap_days_century_years_and_the_far_future() {
    for (seconds, expected) in [
        (951_827_696, "2000-02-29T12:34:56Z"),
        (1_709_210_096, "2024-02-29T12:34:56Z"),
        (4_107_542_400, "2100-03-01T00:00:00Z"),
        (1_798_761_599, "2026-12-31T23:59:59Z"),
        (1_798_761_600, "2027-01-01T00:00:00Z"),
    ] {
        assert_eq!(exported(&[at(seconds)])[0]["time"], expected, "{seconds}");
    }
    let far = exported(&[at(u64::MAX)]);
    assert!(far[0]["time"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn an_export_keeps_awkward_text_empty_fields_repeats_and_order_and_leaves_the_items_alone() {
    let awkward = "She said \"hi\"\\ and left.\nNew line\ttab \u{1} \u{1F600} मेरी उड़ान";
    let items = vec![
        note(Kind::Wrote, awkward, "", "").at(now()),
        note(Kind::Wrote, FLIGHT, "outlook", "A").at(now() + 1),
        note(Kind::Wrote, FLIGHT, "chrome", "B").at(now() + 2),
    ];
    let before = items.clone();
    let text = export_json(&items).unwrap();
    assert_eq!(items, before);
    let back = exported(&items);
    assert_eq!(back[0]["text"], awkward);
    assert_eq!(back[0]["app"], "");
    assert_eq!(back[0]["title"], "");
    assert_eq!(back[1]["app"], "outlook");
    assert_eq!(back[2]["app"], "chrome");
    assert_eq!(back.as_array().unwrap().len(), 3);
    assert!(text.contains("मेरी उड़ान") && text.contains('\u{1F600}'));
    assert!(text.contains("\n  "));
}

#[test]
fn an_export_at_the_store_limit_holds_every_item() {
    let items: Vec<Item> = (0..MAX_ITEMS as u64)
        .map(|n| {
            item(
                &format!("Sentence number {n} that I wrote today"),
                now() + n,
            )
        })
        .collect();
    assert_eq!(exported(&items).as_array().unwrap().len(), MAX_ITEMS);
}

#[test]
fn an_export_includes_items_from_apps_that_are_not_remembered_or_not_used() {
    let dir = directory("export");
    let mut store = open(&dir.join("m.bin"), now());
    store.add(vec![wrote(FLIGHT)], now());
    let config = Config {
        memory_skip_apps: vec!["bank".into()],
        memory_unused_apps: vec!["outlook".into()],
        ..config()
    };
    assert!(!store.forget_excluded(&config).unwrap());
    assert_eq!(exported(store.items()).as_array().unwrap().len(), 1);
}

fn attributed(memory: &Memory, (app, before): (&str, &str), shown: &str) -> Option<Attribution> {
    let field = FieldSnapshot {
        app: app.into(),
        window_title: "Draft".into(),
        window_key: "Draft".into(),
        ..field(before)
    };
    let mut recall = Recall::default();
    recall.pick(
        (&Recent::default(), &Profile::default(), memory),
        &field,
        &config(),
        Instant::now(),
    );
    recall.source_of(&field, shown)
}

fn remembered(text: &str, app: &str, name: &str) -> Option<Remembered> {
    Some(Remembered {
        text: text.into(),
        app: app.into(),
        name: name.into(),
    })
}

#[test]
fn the_label_and_the_item_behind_it_come_from_the_same_pick() {
    let memory = with_filler(vec![
        wrote_in(FRIDAY, "outlook", "Re: vendors"),
        wrote_in(MONDAY, "ms-teams", "Chat | Priya"),
    ]);
    let ask = ("notepad", RENEWAL_QUERY);
    let friday = attributed(&memory, ask, " Friday").unwrap();
    assert_eq!(friday.label, "from Outlook: Re: vendors");
    assert_eq!(friday.item, remembered(FRIDAY, "outlook", "Outlook"));
    let monday = attributed(&memory, ask, " Monday").unwrap();
    assert_eq!(monday.label, "from Teams: Chat | Priya");
    assert_eq!(monday.item, remembered(MONDAY, "ms-teams", "Teams"));
    assert_eq!(attributed(&memory, ask, " Tuesday"), None);
}

#[test]
fn a_memory_without_a_title_is_named_by_its_app_alone() {
    let memory = Memory::default().sync(&[wrote_in(FLIGHT, "OUTLOOK.EXE", "")]);
    let before = "Do you remember when my Lisbon flight departs on Monday at";
    let named = attributed(&memory, ("notepad", before), " quarter to nine").unwrap();
    assert_eq!(named.label, "from Outlook");
    assert_eq!(named.item, remembered(FLIGHT, "OUTLOOK.EXE", "Outlook"));
}

#[test]
fn a_memory_found_by_meaning_is_named_like_one_found_by_words() {
    let memory = memory_of(&[FLIGHT, CATERING], true);
    let named = attributed(&memory, ("notepad", TRIP_QUERY), " Lisbon on Monday").unwrap();
    assert_eq!(named.label, "from Outlook: Re: Q3 offsite");
    assert_eq!(named.item, remembered(FLIGHT, "outlook", "Outlook"));
}

#[test]
fn removing_an_app_forgets_what_came_from_it_in_any_case_and_keeps_the_rest() {
    let dir = directory("skip-app");
    let path = dir.join("m.bin");
    let mut store = open(&path, now());
    store.add(
        vec![
            note(Kind::Wrote, FLIGHT, "ms-teams", "Chat"),
            note(Kind::Wrote, CATERING, "MS-TEAMS", "Other chat"),
            wrote(MONDAY),
        ],
        now(),
    );
    let mut config = config();
    assert!(config.skip_memory("ms-teams"));
    assert!(!config.remembers(r"C:\Apps\MS-Teams.exe"));
    assert!(store.forget_excluded(&config).unwrap());
    assert_eq!(open(&path, now()).items(), [item(MONDAY, now())]);
    assert!(!config.skip_memory("MS-TEAMS"));
    assert!(!store.forget_excluded(&config).unwrap());
}
