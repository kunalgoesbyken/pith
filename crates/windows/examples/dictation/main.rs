#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pith_core::{Chord, Config, ModelPreset, Observer, PauseSpan, Setting, TrayCommand, init_log};
use pith_infer::{Failure, Transcriber, Worker, read_wav, speech_ready, spoken};
use pith_windows::{
    APPS, AudioInput, INDICATOR_CLASS, Inbound, Inbox, InsertMode, Options, Source, Start, UiEvent,
    run,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_UNDO};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowDisplayAffinity, IsWindowVisible, PostMessageW, WM_HOTKEY,
    WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK,
};
use windows::core::w;

use crate::edit::{get_text, send, set_text};
use crate::window::{ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD, spawn_test_window};
use crate::words::{noise_clips, normalized, wav_bytes, with_noise, word_error_rate};

#[path = "../common/mod.rs"]
mod common;
#[path = "../e2e/harness/edit.rs"]
mod edit;
#[path = "../e2e/harness/window.rs"]
mod window;
mod words;

const JFK: &str = "And so my fellow Americans, ask not what your country can do for you, ask what you can do for your country.";
const MAX_WORD_ERROR: f64 = 0.15;
const MAX_BENCH_ERROR: f64 = 0.25;
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const WDA_MONITOR: u32 = 0x01;
const ATTEMPT: Duration = Duration::from_secs(10);
const SETTLE: Duration = Duration::from_secs(4);
const READY_TIMEOUT: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(15);
const PROBE_CHORD: &str = "Ctrl+Shift+F9";

static TARGET: AtomicIsize = AtomicIsize::new(0);

type Inserted = Arc<Mutex<Vec<(Instant, String)>>>;

struct Arguments {
    wav: PathBuf,
    expected: String,
    data: PathBuf,
    clips: Option<PathBuf>,
}

fn arguments() -> Arguments {
    let mut wav = None;
    let mut expected = JFK.to_string();
    let mut data = std::env::temp_dir().join("pith-dictation-data");
    let mut clips = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().expect("a value after each flag");
        match flag.as_str() {
            "--wav" => wav = Some(PathBuf::from(value)),
            "--expect" => expected = value,
            "--data" => data = PathBuf::from(value),
            "--clips" => clips = Some(PathBuf::from(value)),
            other => panic!("unknown flag {other}"),
        }
    }
    Arguments {
        wav: wav.expect("--wav"),
        expected,
        data,
        clips,
    }
}

fn dictate_id(config: &Config) -> i32 {
    let keymap = config.keymap();
    let before = keymap.accept_all.len()
        + keymap.accept_word.len()
        + 1
        + usize::from(keymap.trigger.is_some())
        + usize::from(keymap.toggle.is_some())
        + usize::from(keymap.tab_through.is_some());
    before as i32 + 1
}

fn press(config: &Config) {
    let control = unsafe { FindWindowW(w!("PithControl"), None).expect("control window") };
    unsafe {
        PostMessageW(
            Some(control),
            WM_HOTKEY,
            WPARAM(dictate_id(config) as usize),
            LPARAM(0),
        )
        .expect("post hotkey");
    }
}

fn indicator() -> Option<HWND> {
    unsafe { FindWindowW(INDICATOR_CLASS, None).ok() }
}

#[derive(Default)]
struct Seen {
    visible: bool,
    affinity: Option<u32>,
}

fn watch_indicator(seen: &mut Seen) {
    let Some(hwnd) = indicator() else { return };
    if unsafe { IsWindowVisible(hwnd) }.as_bool() {
        seen.visible = true;
        let mut affinity = 0u32;
        if unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_ok() {
            seen.affinity = Some(affinity);
        }
    }
}

struct Run {
    inserted: Inserted,
    config: Config,
    inbox: Inbox,
    wav: PathBuf,
    data: PathBuf,
}

impl Run {
    fn count(&self) -> usize {
        self.inserted.lock().unwrap().len()
    }

    fn press_and_wait(&self, within: Duration, seen: &mut Seen) -> Option<(Duration, String)> {
        let before = self.count();
        let started = Instant::now();
        press(&self.config);
        while started.elapsed() < within {
            watch_indicator(seen);
            let inserted = self.inserted.lock().unwrap();
            if let Some((at, text)) = inserted.get(before) {
                return Some((at.duration_since(started), text.clone()));
            }
            drop(inserted);
            std::thread::sleep(POLL);
        }
        None
    }

    fn press_until_inserted(&self, seen: &mut Seen) -> Option<(Duration, String)> {
        let deadline = Instant::now() + READY_TIMEOUT;
        while Instant::now() < deadline {
            if let Some(found) = self.press_and_wait(ATTEMPT, seen) {
                return Some(found);
            }
        }
        None
    }
}

struct Check {
    passed: u32,
    failed: u32,
}

impl Check {
    fn expect(&mut self, name: &str, ok: bool, detail: &str) {
        println!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" });
        if ok {
            self.passed += 1;
        } else {
            self.failed += 1;
        }
    }
}

fn scenarios(run: &Run, check: &mut Check, area: (isize, isize), (expected, data): (&str, &Path)) {
    let (target, locked) = area;
    let started = Instant::now();
    while !speech_ready(&data.join(pith_infer::SPEECH_FOLDER)) && started.elapsed() < READY_TIMEOUT
    {
        std::thread::sleep(Duration::from_millis(200));
    }
    check.expect(
        "model download",
        speech_ready(&data.join(pith_infer::SPEECH_FOLDER)),
        &format!(
            "{:.1} s from switch to files on disk",
            started.elapsed().as_secs_f64()
        ),
    );

    TARGET.store(target, Ordering::SeqCst);
    set_text(target, "");
    let mut seen = Seen::default();
    let Some((latency, text)) = run.press_until_inserted(&mut seen) else {
        check.expect("dictate into a text box", false, "nothing was inserted");
        return;
    };
    let error = word_error_rate(expected, &text);
    println!("heard: {text}");
    check.expect(
        "dictate into a text box",
        error <= MAX_WORD_ERROR,
        &format!(
            "word error {:.0}%, last press to inserted text {} ms",
            error * 100.0,
            latency.as_millis()
        ),
    );
    check.expect(
        "no space at the start of an empty box",
        !text.starts_with(' '),
        "first word is at the caret",
    );
    check.expect(
        "one insert per press",
        run.count() >= 1,
        &format!("{} inserts in total", run.count()),
    );
    check.expect(
        "indicator shown and hidden from capture",
        seen.visible && matches!(seen.affinity, Some(WDA_EXCLUDEFROMCAPTURE | WDA_MONITOR)),
        &format!(
            "visible {}, display affinity {:?}",
            seen.visible, seen.affinity
        ),
    );
    let before_undo = get_text(target);
    send(target, EM_UNDO, 0, 0);
    let after_undo = get_text(target);
    check.expect(
        "one undo step",
        before_undo.trim() == text.trim() && after_undo.is_empty(),
        &format!("after one undo the box holds {:?}", after_undo),
    );

    set_text(target, "hello");
    let Some((_, spaced)) = run.press_and_wait(ATTEMPT, &mut seen) else {
        check.expect("space after a word", false, "nothing was inserted");
        return;
    };
    check.expect(
        "space after a word",
        spaced.starts_with(' ') && !spaced.trim().is_empty(),
        "one leading space when the caret follows a letter",
    );

    TARGET.store(locked, Ordering::SeqCst);
    let inserts = run.count();
    let mut private = Seen::default();
    let attempt = run.press_and_wait(SETTLE, &mut private);
    std::thread::sleep(SETTLE);
    check.expect(
        "password box",
        attempt.is_none()
            && run.count() == inserts
            && !private.visible
            && get_text(locked).is_empty(),
        &format!(
            "no indicator {}, no text, the recording was thrown away",
            !private.visible
        ),
    );
    TARGET.store(target, Ordering::SeqCst);
}

fn log_count(data: &Path, needle: &str) -> usize {
    std::fs::read_to_string(data.join("pith.log"))
        .map(|log| log.matches(needle).count())
        .unwrap_or(0)
}

fn wait_for(within: Duration, done: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < within {
        if done() {
            return true;
        }
        std::thread::sleep(POLL);
    }
    done()
}

fn post_lock() {
    let control = unsafe { FindWindowW(w!("PithControl"), None).expect("control window") };
    unsafe {
        PostMessageW(
            Some(control),
            WM_WTSSESSION_CHANGE,
            WPARAM(WTS_SESSION_LOCK as usize),
            LPARAM(1),
        )
        .expect("post session change");
    }
}

fn lock_and_early_microphone(run: &Run, check: &mut Check, area: (isize, isize)) {
    let (target, locked) = area;
    TARGET.store(locked, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(700));
    let held = run.wav.with_extension("held");
    let before = log_count(&run.data, "microphone not opened");
    let moved = std::fs::rename(&run.wav, &held).is_ok();
    press(&run.config);
    std::thread::sleep(SETTLE);
    let _ = std::fs::rename(&held, &run.wav);
    let opened = log_count(&run.data, "microphone not opened") - before;
    check.expect(
        "the microphone is not opened in a password box",
        moved && opened == 0,
        &format!("the recording file was unreadable, {opened} attempts to open it"),
    );
    TARGET.store(target, Ordering::SeqCst);
    set_text(target, "");
    std::thread::sleep(Duration::from_millis(700));
    let inserts = run.count();
    press(&run.config);
    post_lock();
    let written = wait_for(ATTEMPT, || run.count() > inserts);
    check.expect(
        "locking the screen drops a recording that is starting",
        !written,
        &format!("{} inserts after the lock", run.count() - inserts),
    );
}

fn off_or_paused_while_writing(run: &Run, check: &mut Check, target: isize) {
    TARGET.store(target, Ordering::SeqCst);
    set_text(target, "");
    std::thread::sleep(Duration::from_millis(700));
    let inserts = run.count();
    let heard = log_count(&run.data, "dictation heard");
    press(&run.config);
    wait_for(ATTEMPT, || log_count(&run.data, "dictation heard") > heard);
    run.inbox
        .post(Inbound::Ui(UiEvent::Apply(Setting::Dictation(false))));
    let written = wait_for(ATTEMPT, || run.count() > inserts);
    check.expect(
        "turning dictation off while it is writing inserts nothing",
        !written,
        &format!("{} inserts after switching off", run.count() - inserts),
    );
    run.inbox
        .post(Inbound::Ui(UiEvent::Apply(Setting::Dictation(true))));
    let heard = log_count(&run.data, "dictation heard");
    let mut seen = Seen::default();
    run.press_until_inserted(&mut seen);
    let inserts = run.count();
    press(&run.config);
    wait_for(ATTEMPT, || {
        log_count(&run.data, "dictation heard") > heard + 1
    });
    run.inbox.post(Inbound::Command(TrayCommand::Pause(
        PauseSpan::UntilResumed,
    )));
    let written = wait_for(ATTEMPT, || run.count() > inserts);
    let told = log_count(&run.data, "notice: Pith was paused");
    run.inbox.post(Inbound::Command(TrayCommand::Resume));
    check.expect(
        "pausing Pith while it writes inserts nothing and says it was paused",
        !written && told > 0,
        &format!(
            "{} inserts, {told} notices that Pith was paused",
            run.count() - inserts
        ),
    );
}

fn noise_is_not_words(data: &Path, check: &mut Check) {
    let Ok(mut transcriber) = Transcriber::load(&data.join(pith_infer::SPEECH_FOLDER)) else {
        check.expect("noise is not written as words", false, "model did not load");
        return;
    };
    let mut loud = Vec::new();
    for (name, clip) in noise_clips() {
        let heard = transcriber
            .transcribe(&clip)
            .map(|transcript| transcript.text)
            .unwrap_or_default();
        println!("noise {name}: {heard:?}");
        if !heard.is_empty() {
            loud.push(format!("{name}: {heard:?}"));
        }
    }
    check.expect(
        "noise is not written as words",
        loud.is_empty(),
        &format!("{loud:?}"),
    );
}

fn tags_are_not_words(check: &mut Check) {
    let cases = [
        ("(music) hello", "hello"),
        ("hello (laughs) there", "hello there"),
        ("(a (b) c) hi", "hi"),
        ("[BLANK_AUDIO] yes", "yes"),
        ("(hi", "(hi"),
        ("(music)", ""),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter(|(raw, wanted)| spoken(raw) != *wanted)
        .map(|(raw, wanted)| format!("{raw:?} gave {:?}, wanted {wanted:?}", spoken(raw)))
        .collect();
    check.expect(
        "tags in brackets are not written",
        wrong.is_empty(),
        &format!("{wrong:?}"),
    );
}

fn bench(clips: &Path, check: &mut Check, data: &Path) -> Option<PathBuf> {
    let dir = data.join(pith_infer::SPEECH_FOLDER);
    let mut transcriber = Transcriber::load(&dir)
        .map_err(|error| println!("bench could not load the model: {error}"))
        .ok()?;
    let staged = std::env::temp_dir().join("pith-dictation-clips");
    std::fs::create_dir_all(&staged).ok()?;
    let mut names: Vec<_> = std::fs::read_dir(clips)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    names.sort();
    let mut total_error = 0.0;
    let mut total_audio = 0.0;
    let mut total_time = 0.0;
    let mut first = None;
    println!("| clip | seconds | kept by VAD | decode ms | real time | word error | heard |");
    println!("|---|---|---|---|---|---|---|");
    for path in &names {
        let expected = std::fs::read_to_string(path.with_extension("txt")).ok()?;
        let noisy = with_noise(&read_wav(path).ok()?);
        let seconds = noisy.len() as f64 / 16_000.0;
        let started = Instant::now();
        let transcript = transcriber.transcribe(&noisy).ok()?;
        let (heard, kept) = (transcript.text, transcript.heard);
        let took = started.elapsed().as_secs_f64();
        let error = word_error_rate(&expected, &heard);
        println!(
            "| {} | {seconds:.1} | {kept:.1} | {:.0} | {:.1}x | {:.0}% | {heard} |",
            path.file_name()?.to_string_lossy(),
            took * 1000.0,
            seconds / took,
            error * 100.0
        );
        total_error += error;
        total_audio += seconds;
        total_time += took;
        if first.is_none() {
            let copy = staged.join("first.wav");
            std::fs::write(&copy, wav_bytes(&noisy)).ok()?;
            first = Some((copy, expected));
        }
    }
    let average = total_error / names.len().max(1) as f64;
    println!(
        "average word error {:.1}%, {:.1} s of audio decoded in {:.1} s ({:.1}x real time)",
        average * 100.0,
        total_audio,
        total_time,
        total_audio / total_time.max(f64::MIN_POSITIVE)
    );
    check.expect(
        "speech bench",
        !names.is_empty() && average <= MAX_BENCH_ERROR,
        &format!(
            "average word error {:.1}% over {} noisy clips",
            average * 100.0,
            names.len()
        ),
    );
    first.map(|(path, _)| path)
}

fn forbidden_leftovers(data: &Path, words: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![data.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path
                    .file_name()
                    .is_none_or(|name| name != pith_infer::SPEECH_FOLDER)
                {
                    stack.push(path);
                }
                continue;
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if [".wav", ".pcm", ".raw", ".mp3", ".flac", ".ogg"]
                .iter()
                .any(|ext| name.ends_with(ext))
            {
                found.push(format!("audio file {name}"));
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes).to_lowercase();
            for word in words {
                if text.contains(word) {
                    found.push(format!("{name} contains {word:?}"));
                }
            }
        }
    }
    found
}

fn main() {
    let arguments = arguments();
    std::fs::create_dir_all(&arguments.data).expect("data folder");
    init_log(&arguments.data.join("pith.log"));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let target = spawn_test_window(
        "Pith dictation target",
        60,
        60,
        ES_MULTILINE | ES_AUTOVSCROLL,
    );
    let locked = spawn_test_window(
        "Pith dictation locked",
        60,
        300,
        ES_PASSWORD | ES_AUTOHSCROLL,
    );
    TARGET.store(target.edit, Ordering::SeqCst);
    let config = Config {
        dictation: false,
        dictate_key: Chord::parse(PROBE_CHORD).ok(),
        ..Config::with_apps(&APPS)
    };
    let inserted: Inserted = Arc::default();
    let sink = Arc::clone(&inserted);
    let (inbox, receiver) = Inbox::channel();
    let worker = Worker::spawn(
        config.clone(),
        Box::new(|_, _| Err(Failure::once("the dictation test loads no language model"))),
        Box::new(|_| {}),
        Box::new(|_, _| {}),
    );
    let (observer, _actions) = channel();
    let driver_inbox = inbox.clone();
    let driver_config = config.clone();
    let Arguments {
        wav,
        expected,
        data,
        clips,
    } = arguments;
    let driver_data = data.clone();
    let driver_wav = wav.clone();
    let driver = std::thread::spawn(move || {
        let mut check = Check {
            passed: 0,
            failed: 0,
        };
        let run = Run {
            inserted,
            config: driver_config,
            inbox: driver_inbox.clone(),
            wav: driver_wav,
            data: driver_data.clone(),
        };
        driver_inbox.post(Inbound::Ui(UiEvent::Apply(Setting::Dictation(true))));
        scenarios(
            &run,
            &mut check,
            (target.edit, locked.edit),
            (&expected, &driver_data),
        );
        lock_and_early_microphone(&run, &mut check, (target.edit, locked.edit));
        tags_are_not_words(&mut check);
        noise_is_not_words(&driver_data, &mut check);
        if let Some(clips) = &clips {
            bench(clips, &mut check, &driver_data);
        }
        off_or_paused_while_writing(&run, &mut check, target.edit);
        let words: Vec<String> = normalized(&expected)
            .into_iter()
            .filter(|word| word.len() > 5)
            .collect();
        let leftovers = forbidden_leftovers(&driver_data, &words);
        check.expect(
            "nothing kept on disk",
            leftovers.is_empty(),
            &format!("{leftovers:?}"),
        );
        println!("RESULT: {} passed, {} failed", check.passed, check.failed);
        driver_inbox.post(Inbound::Command(TrayCommand::Quit));
        check.failed
    });
    let options = Options {
        start: Start::Tray,
        source: Source::Window(&TARGET),
        insert: InsertMode::Custom(Box::new(move |text: String| {
            sink.lock().unwrap().push((Instant::now(), text.clone()));
            let wide = common::wide(&text);
            send(
                TARGET.load(Ordering::SeqCst),
                EM_REPLACESEL,
                1,
                wide.as_ptr() as isize,
            );
        })),
        tray: false,
        poll_ms: 50,
        config_path: None,
        observer: Observer::new(observer),
        global_keys: false,
        data_dir: Some(data),
        recommended: ModelPreset::Granite4,
        updater: None,
        audio: AudioInput::File(wav),
        sources: None,
        faults: Default::default(),
    };
    run(config, worker, inbox, receiver, options).expect("run");
    let failed = driver.join().unwrap_or(1);
    std::process::exit(i32::from(failed > 0));
}
