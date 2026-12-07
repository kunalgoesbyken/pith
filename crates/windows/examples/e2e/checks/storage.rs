use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pith_core::{
    Config, FieldSnapshot, Glimpse, Memory, MemoryKind, MemoryStore, Note, Profile, ProfileStore,
    Recall, Recent, Setting, SourceEntry, SourceKind, SourceStore, Sources, Stats, Vault,
    VaultError, export_json,
};
use pith_windows::{APPS, DpapiVault, Inbound, UiEvent};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IDNO, PostMessageW, SendMessageW, WM_COMMAND, WM_ENDSESSION, WM_QUERYENDSESSION,
};
use windows::core::{PCWSTR, w};

use crate::common::wide;

use crate::checks::diagnostics::status_line;
use crate::harness::fixtures::{PROSE, rig_config};
use crate::harness::rig::Rig;

const DAY: u64 = 24 * 60 * 60;
const FLIGHT: &str = "My flight to Lisbon departs on Monday at a quarter to nine.";
const TRIP_QUERY: &str = "Remind me that my flight to Lisbon departs on Monday at";
const SESSION_NOTE: &str =
    "The zebra crossing permits for the Madrid depot expire before the third of June.";
const SESSION_WORDS: &str = "Madrid depot";
const PROMPT_NOTE: &str =
    "The ferry timetable for the Porto harbour changes before the fourth of July.";
const PROMPT_WORDS: &str = "Porto harbour";
const PROMPT_TITLE: &str = "Forget my style";
const PROMPT_APPEARS: Duration = Duration::from_secs(5);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn scratch(rig: &Rig, name: &str) -> PathBuf {
    let dir = rig.out_dir.join(format!("storage-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the scratch folder");
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn note(text: &str) -> Note {
    Note {
        kind: MemoryKind::Wrote,
        text: text.to_string(),
        app: "outlook".to_string(),
        title: "Re: Q3 offsite".to_string(),
    }
}

fn memory_store(path: &Path) -> MemoryStore {
    MemoryStore::open(path.to_path_buf(), Box::new(DpapiVault), now()).expect("open the store")
}

fn recalled(memory: &Memory, config: &Config, before: &str) -> Vec<String> {
    let field = FieldSnapshot {
        field_id: 1,
        app: "notepad".into(),
        window_title: "Draft".into(),
        window_key: "Draft".into(),
        before: before.into(),
        ..Default::default()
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

pub(crate) fn config_recovery(rig: &mut Rig) {
    let dir = scratch(rig, "config");
    let path = dir.join("config.toml");
    let text = "# mine\nmodel = \"Small\"\nblocked_apps = [\"Notepad\"]\nmemory_skip_apps = [\"chrome\"]\nghost_opacity = 70\n";
    std::fs::write(&path, text).expect("write the config");
    rig.check(
        "control: the strict loader refuses the whole file for one bad key",
        Config::from_toml(text, &APPS).is_err(),
        String::new(),
    );
    let recovered = Config::load_recovering(&path, &APPS);
    rig.check(
        "a config with one bad key keeps blocked_apps in force",
        recovered.config.is_blocked("notepad") && recovered.keys() == ["model"],
        format!("{:?}", recovered.ignored),
    );
    rig.check(
        "a config with one bad key keeps every other key and names the bad one",
        recovered.config.ghost_opacity == 70
            && recovered.config.memory_skip_apps == ["chrome"]
            && recovered
                .notice()
                .is_some_and(|notice| notice.contains("model"))
            && !recovered.locked(),
        format!("{:?}", recovered.notice()),
    );
    rig.check(
        "loading a config with a bad key never rewrites the file",
        std::fs::read_to_string(&path).is_ok_and(|kept| kept == text),
        String::new(),
    );
    let wrong_type = Config::recover("blocked_apps = \"Notepad\"\nghost_opacity = 70\n", &APPS);
    rig.check(
        "a privacy list that cannot be read pauses Pith and is named",
        wrong_type.locked()
            && !wrong_type.config.enabled
            && wrong_type
                .notice()
                .is_some_and(|notice| notice.contains("blocked_apps")),
        format!("{:?}", wrong_type.notice()),
    );
    let syntax = Config::recover("= [", &APPS);
    rig.check(
        "a file that is not TOML pauses Pith instead of falling back to open defaults",
        syntax.locked() && !syntax.config.enabled && syntax.unreadable.is_some(),
        format!("{:?}", syntax.notice()),
    );
    let clash = Config::recover(
        "accept_keys = [\"Tab\"]\naccept_word_keys = [\"Tab\"]\nghost_opacity = 70\n",
        &APPS,
    );
    rig.check(
        "two keys that clash on their own are told apart: the later one is dropped and named",
        clash.keys() == ["accept_word_keys"] && clash.config.ghost_opacity == 70,
        format!("{:?}", clash.ignored),
    );
    let clean = Config::recover(
        "\u{feff}ghost_opacity = 70\r\n# note\r\nblocked_apps = []\r\n",
        &APPS,
    );
    rig.check(
        "a byte order mark with Windows line endings loads with no notice",
        clean.is_clean() && clean.config.ghost_opacity == 70,
        format!("{:?}", clean.notice()),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn restore(path: &Path, original: Option<Vec<u8>>) {
    match original {
        Some(bytes) => {
            let _ = std::fs::write(path, bytes);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(crate) fn settings_notice(rig: &mut Rig) {
    let path = rig.data_dir.join("config.toml");
    let original = std::fs::read(&path).ok();
    let broken = b"= [ this is not toml\n";
    std::fs::write(&path, broken).expect("write the broken file");
    rig.apply(Setting::TypoFix(false));
    let status = status_line(rig);
    rig.check(
        "a persist failure shows the notice",
        status.starts_with("Settings not saved"),
        status.clone(),
    );
    rig.check(
        "a persist failure never writes defaults over the file",
        std::fs::read(&path).is_ok_and(|kept| kept == broken),
        String::new(),
    );
    let bad_copy = |dir: &Path| {
        names(dir)
            .into_iter()
            .any(|name| name.starts_with("config.toml.bad"))
    };
    rig.inbox.post(Inbound::Ui(UiEvent::RepairConfig));
    rig.settle(Duration::from_millis(600));
    let status = status_line(rig);
    let kept: Vec<Vec<u8>> = names(&rig.data_dir)
        .into_iter()
        .filter(|name| name.starts_with("config.toml.bad"))
        .filter_map(|name| std::fs::read(rig.data_dir.join(name)).ok())
        .collect();
    rig.check(
        "the reset route keeps the old file as a .bad copy and clears the notice",
        bad_copy(&rig.data_dir)
            && kept.iter().any(|copy| copy == broken)
            && !status.starts_with("Settings"),
        status.clone(),
    );
    rig.apply(Setting::TypoFix(true));
    let source = "model = \"Small\"\nblocked_apps = [\"Notepad\"]\n";
    std::fs::write(&path, source).expect("write the file with one bad key");
    rig.apply(Setting::TypoFix(false));
    let status = status_line(rig);
    let after = std::fs::read_to_string(&path).unwrap_or_default();
    rig.check(
        "a bad key does not stop other settings from being saved, the bad line stays",
        after.contains("model = \"Small\"")
            && after.contains("blocked_apps = [\"Notepad\"]")
            && after.contains("typo_fix = false"),
        format!("{status} | {after:?}"),
    );
    rig.apply(Setting::Model(pith_core::ModelPreset::Standard));
    let status = status_line(rig);
    let after = std::fs::read_to_string(&path).unwrap_or_default();
    rig.check(
        "changing the bad setting itself replaces the bad value and the notice goes away",
        !after.contains("\"Small\"")
            && after.contains("blocked_apps")
            && !status.starts_with("Settings"),
        format!("{status} | {after:?}"),
    );
    rig.apply(Setting::TypoFix(true));
    restore(&path, original);
    for name in names(&rig.data_dir) {
        if name.starts_with("config.toml.bad") {
            let _ = std::fs::remove_file(rig.data_dir.join(name));
        }
    }
    rig.apply(Setting::TypoFix(true));
}

pub(crate) fn memory_age(rig: &mut Rig) {
    let dir = scratch(rig, "age");
    let path = dir.join("memory.bin");
    let at = now();
    let mut store = memory_store(&path);
    store.add(vec![note(FLIGHT)], at - 31 * DAY);
    store.add(
        vec![note(
            "The catering quote for thirty people came to a fair price.",
        )],
        at - 30 * DAY + 60,
    );
    let listed: Vec<String> = store.fresh(at).into_iter().map(|item| item.text).collect();
    rig.check(
        "entries older than 30 days are not returned by the list, the one just inside the limit is",
        !listed.iter().any(|text| text == FLIGHT)
            && listed.iter().any(|text| text.contains("catering")),
        format!("{} listed", listed.len()),
    );
    let exported = export_json(&store.fresh(at)).unwrap_or_default();
    rig.check(
        "entries older than 30 days are not exported",
        !exported.contains("Lisbon") && exported.contains("catering"),
        String::new(),
    );
    let config = Config {
        long_memory: true,
        ..rig_config()
    };
    let with_old = Memory::default().sync(store.items());
    let stale = recalled(&with_old, &config, TRIP_QUERY);
    let young = {
        let mut other = memory_store(&dir.join("young.bin"));
        other.add(vec![note(FLIGHT)], at);
        recalled(&Memory::default().sync(other.items()), &config, TRIP_QUERY)
    };
    rig.check(
        "an entry older than 30 days is not recalled even while it is still in the store, the same sentence made today is",
        stale.is_empty() && young.iter().any(|line| line == FLIGHT),
        format!("old {stale:?} today {young:?}"),
    );
    let removed = store.expire(at).unwrap_or(false);
    rig.check(
        "the periodic trim removes the expired entry",
        removed && !store.items().iter().any(|item| item.text == FLIGHT),
        String::new(),
    );
    let entry = |kind: SourceKind, days: u64| SourceEntry {
        kind,
        title: "Harbour invoice".into(),
        text: "The invoice 4471 for the harbour crane rental is still unpaid.".into(),
        at: at - days * DAY,
    };
    let mut sources = SourceStore::open(dir.join("sources.bin"), Box::new(DpapiVault), at)
        .expect("open the sources store");
    sources
        .replace(SourceKind::Outlook, vec![entry(SourceKind::Outlook, 1)], at)
        .expect("save the sources");
    let on = Config {
        source_outlook: true,
        long_memory: true,
        ..rig_config()
    };
    let invoice = "Could you confirm the transfer date for invoice 4471 on the harbour crane rental, because ";
    let recent =
        Memory::default().with_sources(Arc::new(Sources::new(&[entry(SourceKind::Outlook, 1)])));
    let aged =
        Memory::default().with_sources(Arc::new(Sources::new(&[entry(SourceKind::Outlook, 40)])));
    rig.check(
        "a connected source entry past its keep time is not recalled, a fresh one is",
        recalled(&aged, &on, invoice).is_empty() && !recalled(&recent, &on, invoice).is_empty(),
        format!("{:?}", recalled(&aged, &on, invoice)),
    );
    rig.check(
        "the connected source count leaves out expired entries",
        sources.count(SourceKind::Outlook, at) == 1
            && sources.count(SourceKind::Outlook, at + 40 * DAY) == 0,
        String::new(),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

pub(crate) fn erase_everything(rig: &mut Rig) {
    let dir = scratch(rig, "erase");
    let at = now();
    let path = dir.join("memory.bin");
    let mut store = memory_store(&path);
    store.add(vec![note(FLIGHT)], at);
    store.flush().expect("save the store");
    std::fs::write(dir.join("memory.bin.tmp"), b"half written").unwrap();
    std::fs::write(dir.join("memory.bin.bad"), b"old one").unwrap();
    std::fs::write(dir.join("memory.bin.bad.1"), b"older one").unwrap();
    store.erase().expect("erase the store");
    let left = names(&dir);
    rig.check(
        "erase leaves no live file, no .bad and no .tmp",
        left.is_empty(),
        format!("{left:?}"),
    );
    let mut sources = SourceStore::open(dir.join("sources.bin"), Box::new(DpapiVault), at).unwrap();
    sources
        .set_calendar("https://example.com/private.ics")
        .expect("save the link");
    std::fs::write(dir.join("sources.bin.tmp"), b"half written").unwrap();
    std::fs::write(dir.join("sources.bin.bad.2"), b"old one").unwrap();
    sources.erase().expect("erase the sources");
    let mut profile = ProfileStore::open(dir.join("about.bin"), Box::new(DpapiVault)).unwrap();
    let (lines, _) = Profile::typed("I live in Bengaluru");
    profile.save(lines).expect("save the profile");
    std::fs::write(dir.join("about.bin.tmp"), b"half written").unwrap();
    std::fs::write(dir.join("about.bin.bad"), b"old one").unwrap();
    profile.erase().expect("erase the profile");
    let left = names(&dir);
    rig.check(
        "erase leaves no .bad or .tmp for the sources and about stores either",
        left.is_empty(),
        format!("{left:?}"),
    );
    let mut store = memory_store(&path);
    store.add(vec![note(FLIGHT)], at);
    store.flush().expect("save the store");
    std::fs::write(
        dir.join("memory.bin.bad"),
        b"a copy that holds the sentence",
    )
    .unwrap();
    store.forget(FLIGHT, at).expect("forget the sentence");
    rig.check(
        "Forget removes the set-aside copies as well as rewriting the live file",
        !names(&dir)
            .iter()
            .any(|name| name.starts_with("memory.bin.bad")),
        format!("{:?}", names(&dir)),
    );
    std::fs::write(dir.join("memory.bin.tmp"), b"left by a crash").unwrap();
    let mut again = memory_store(&path);
    again.add(vec![note(FLIGHT)], at);
    again.flush().expect("save the store");
    rig.check(
        "the next save replaces a .tmp left behind by a crash",
        !dir.join("memory.bin.tmp").exists() && path.exists(),
        format!("{:?}", names(&dir)),
    );
    let old = dir.join("memory.bin.bad");
    let young = dir.join("memory.bin.bad.1");
    std::fs::write(&old, b"31 days old").unwrap();
    std::fs::write(&young, b"29 days old").unwrap();
    let stamp = |file: &Path, days: u64| {
        std::fs::File::options()
            .write(true)
            .open(file)
            .and_then(|handle| {
                handle.set_modified(SystemTime::now() - Duration::from_secs(days * DAY))
            })
    };
    stamp(&old, 31).expect("age the old copy");
    stamp(&young, 29).expect("age the young copy");
    let _ = memory_store(&path);
    rig.check(
        "a .bad copy older than 30 days is deleted on open, a younger one stays",
        !old.exists() && young.exists(),
        format!("{:?}", names(&dir)),
    );
    stamp(&young, 31).expect("age the young copy");
    let mut store = memory_store(&path);
    let _ = store.expire(now());
    rig.check(
        "the periodic trim deletes a .bad copy once it is older than 30 days",
        !young.exists(),
        format!("{:?}", names(&dir)),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

struct Offline;

impl Vault for Offline {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    fn open(&self, _: &[u8]) -> Result<Vec<u8>, VaultError> {
        Err(VaultError::Unavailable("the service is not running".into()))
    }
}

pub(crate) fn set_aside_rules(rig: &mut Rig) {
    let dir = scratch(rig, "aside");
    let path = dir.join("memory.bin");
    let first = b"first damaged file \xff";
    std::fs::write(&path, first).unwrap();
    let opened = MemoryStore::open(path.clone(), Box::new(DpapiVault), now());
    rig.check(
        "a damaged store is set aside under the real DPAPI vault and the store opens empty",
        opened.as_ref().is_ok_and(|store| store.items().is_empty())
            && std::fs::read(dir.join("memory.bin.bad")).is_ok_and(|kept| kept == first),
        format!("{:?}", names(&dir)),
    );
    std::fs::write(&path, b"second damaged file \xfe").unwrap();
    let _ = MemoryStore::open(path.clone(), Box::new(DpapiVault), now());
    rig.check(
        "a second corrupt open does not overwrite the first .bad",
        std::fs::read(dir.join("memory.bin.bad")).is_ok_and(|kept| kept == first)
            && std::fs::read(dir.join("memory.bin.bad.1"))
                .is_ok_and(|kept| kept == b"second damaged file \xfe"),
        format!("{:?}", names(&dir)),
    );
    let sealed = b"bytes a vault that is only offline could still read";
    std::fs::write(&path, sealed).unwrap();
    let before = names(&dir);
    let offline = MemoryStore::open(path.clone(), Box::new(Offline), now());
    rig.check(
        "a vault that is only unavailable leaves the file alone and tries again later",
        offline.is_err()
            && std::fs::read(&path).is_ok_and(|kept| kept == sealed)
            && names(&dir) == before,
        format!("{:?}", names(&dir)),
    );
    let mut store = memory_store(&dir.join("fresh.bin"));
    store.add(vec![note(FLIGHT)], now());
    store.flush().expect("save the store");
    rig.check(
        "a saved store leaves no .tmp behind",
        !dir.join("fresh.bin.tmp").exists() && dir.join("fresh.bin").exists(),
        format!("{:?}", names(&dir)),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn control() -> windows::Win32::Foundation::HWND {
    unsafe { FindWindowW(w!("PithControl"), None).expect("control window") }
}

pub(crate) fn end_of_session(rig: &mut Rig) {
    let file = rig.data_dir.join("memory.bin");
    let holds = |needle: &str| {
        MemoryStore::open(file.clone(), Box::new(DpapiVault), now())
            .is_ok_and(|store| store.items().iter().any(|item| item.text.contains(needle)))
    };
    unsafe {
        SendMessageW(control(), WM_ENDSESSION, Some(WPARAM(1)), Some(LPARAM(0)));
    }
    let accepted = unsafe { SendMessageW(control(), WM_QUERYENDSESSION, None, None) };
    rig.check(
        "WM_QUERYENDSESSION is answered yes",
        accepted.0 == 1,
        format!("{}", accepted.0),
    );
    rig.apply(Setting::LongMemory(true));
    rig.inbox.post(Inbound::Seen(Glimpse {
        app: "slack".into(),
        title: "Team".into(),
        text: SESSION_NOTE.into(),
        at: Instant::now(),
        window: 0,
    }));
    rig.settle(Duration::from_millis(1500));
    rig.check(
        "control: the new memory sentence is not on disk yet, the app saves memory every two minutes",
        !holds(SESSION_WORDS),
        String::new(),
    );
    let text = SESSION_WORDS;
    rig.suggestion_for(rig.a, &PROSE, 1);
    unsafe {
        SendMessageW(control(), WM_ENDSESSION, Some(WPARAM(0)), Some(LPARAM(0)));
    }
    rig.check(
        "a cancelled session end (wParam 0) flushes nothing",
        !holds(text),
        String::new(),
    );
    unsafe {
        SendMessageW(control(), WM_ENDSESSION, Some(WPARAM(1)), Some(LPARAM(0)));
    }
    rig.check(
        "WM_ENDSESSION flushes memory before the message returns",
        holds(text),
        String::new(),
    );
    let stats = Stats::load(&rig.data_dir.join("stats.toml")).map(|stats| stats.total().shown);
    rig.check(
        "WM_ENDSESSION flushes the stats file with the suggestions shown so far",
        stats.as_ref().is_ok_and(|shown| *shown >= 1),
        format!("{stats:?}"),
    );
    rig.apply(Setting::LongMemory(true));
    rig.inbox.post(Inbound::Seen(Glimpse {
        app: "slack".into(),
        title: "Team".into(),
        text: PROMPT_NOTE.into(),
        at: Instant::now(),
        window: 0,
    }));
    rig.settle(Duration::from_millis(1500));
    rig.check(
        "control: the second memory sentence is not on disk yet",
        !holds(PROMPT_WORDS),
        String::new(),
    );
    rig.inbox.post(Inbound::Ui(UiEvent::ForgetStyle));
    let title = wide(PROMPT_TITLE);
    let started = Instant::now();
    let prompt = loop {
        match unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) } {
            Ok(dialog) => break Some(dialog),
            Err(_) if started.elapsed() > PROMPT_APPEARS => break None,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    rig.check(
        "setup: a confirm box is open",
        prompt.is_some(),
        String::new(),
    );
    unsafe {
        SendMessageW(control(), WM_ENDSESSION, Some(WPARAM(1)), Some(LPARAM(0)));
    }
    rig.check(
        "WM_ENDSESSION flushes memory while a confirm box is open",
        holds(PROMPT_WORDS),
        String::new(),
    );
    if let Some(dialog) = prompt {
        unsafe {
            let _ = PostMessageW(Some(dialog), WM_COMMAND, WPARAM(IDNO.0 as usize), LPARAM(0));
        }
    }
    rig.settle(Duration::from_millis(500));
    rig.apply(Setting::LongMemory(false));
}
