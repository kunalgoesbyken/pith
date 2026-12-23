use std::cell::Cell;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use pith_core::{Config, ModelPreset, Setting, available_cores};
use pith_infer::{
    Backend, Failure, ModelSpec, SPEECH_FILES, SPEECH_FOLDER, download, models_dir,
    resolve_backend, speech_ready,
};
use pith_windows::{Inbound, UiEvent};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IDOK, IDYES, PostMessageW, WM_COMMAND};
use windows::core::{PCWSTR, w};

use crate::harness::fixtures::PROSE;
use crate::harness::rig::Rig;
use crate::harness::slow::{normal_network, slow_network};

const SETTINGS_FILE: &str = "config.toml";
const DIALOG_CLASS: PCWSTR = w!("#32770");
const PART_SUFFIX: &str = ".part";
const PROXY_NOWHERE: &str = "http://127.0.0.1:1";
const DOWNLOAD_STARTS: Duration = Duration::from_secs(90);
const DOWNLOAD_FINISHES: Duration = Duration::from_secs(420);
const ERASE_FINISHES: Duration = Duration::from_secs(30);
const FAILURE_SETTLES: Duration = Duration::from_secs(8);
const SETTLES: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(2);
const SLOW_BYTES_PER_SECOND: usize = 3 * 1024 * 1024;
const GAP: Duration = Duration::from_millis(150);
const DAMAGED_BYTES: usize = 200_000;
const DAMAGED_PIECES: usize = 10;
const SLOW_PIECE_GAP: Duration = Duration::from_millis(700);
const HEADER_END: &[u8] = b"\r\n\r\n";
const NO_SUCH_SHA256: &str = "0000000000000000000000000000000000000000000000000000000000000000";

static DAMAGED_SERVER: Mutex<Option<String>> = Mutex::new(None);

fn answer_with_damaged_file(mut client: TcpStream, gap: Duration) {
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(HEADER_END) {
        if client.read_exact(&mut byte).is_err() {
            return;
        }
        request.push(byte[0]);
    }
    let head =
        format!("HTTP/1.1 200 OK\r\nContent-Length: {DAMAGED_BYTES}\r\nConnection: close\r\n\r\n");
    let _ = client.write_all(head.as_bytes());
    for _ in 0..DAMAGED_PIECES {
        if client
            .write_all(&vec![7u8; DAMAGED_BYTES / DAMAGED_PIECES])
            .is_err()
        {
            return;
        }
        std::thread::sleep(gap);
    }
}

fn serve_damaged_file(gap: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("damaged file server");
    let url = format!(
        "http://{}/model.gguf",
        listener.local_addr().expect("address")
    );
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            std::thread::spawn(move || answer_with_damaged_file(client, gap));
        }
    });
    url
}

pub(crate) fn prepare_other_model(
    config: &Config,
    models: &Path,
    superseded: &dyn Fn() -> bool,
) -> Result<Backend, Failure> {
    let served = DAMAGED_SERVER.lock().ok().and_then(|url| url.clone());
    let Some(url) = served else {
        return resolve_backend(config, ModelPreset::Standard, models, superseded, &|_| {});
    };
    let spec = ModelSpec {
        file: ModelPreset::Large.spec().file,
        url: Box::leak(url.into_boxed_str()),
        bytes: DAMAGED_BYTES as u64,
        sha256: NO_SUCH_SHA256,
    };
    let model_path = download(&spec, models, superseded, &|_| {})?;
    Ok(Backend::Local {
        model_path,
        threads: config.resolved_threads(available_cores()),
        context_tokens: config.context_tokens,
        runtime: config.inference_runtime,
        idle_unload_secs: config.idle_unload_secs,
    })
}

fn names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn has_part_with_bytes(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry.file_name().to_string_lossy().ends_with(PART_SUFFIX)
                && fs::metadata(entry.path()).is_ok_and(|meta| meta.len() > 0)
        })
    })
}

fn wait_until(limit: Duration, condition: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if condition() {
            return true;
        }
        std::thread::sleep(POLL);
    }
    condition()
}

fn set_dictation(rig: &Rig, on: bool) {
    rig.inbox
        .post(Inbound::Ui(UiEvent::Apply(Setting::Dictation(on))));
}

pub(crate) fn rapid_voice_toggle(rig: &mut Rig) {
    let dir = rig.data_dir.join(SPEECH_FOLDER);
    slow_network(SLOW_BYTES_PER_SECOND);
    set_dictation(rig, true);
    let started = wait_until(DOWNLOAD_STARTS, || has_part_with_bytes(&dir));
    rig.check(
        "the speech download starts and saves a part",
        started,
        format!("{:?}", names(&dir)),
    );
    for _ in 0..2 {
        set_dictation(rig, false);
        set_dictation(rig, true);
        std::thread::sleep(GAP);
    }
    let ready = wait_until(DOWNLOAD_FINISHES, || speech_ready(&dir));
    normal_network();
    let left = names(&dir);
    let mut wanted: Vec<String> = SPEECH_FILES
        .iter()
        .map(|spec| spec.file.to_string())
        .collect();
    wanted.sort();
    let mut found = left.clone();
    found.sort();
    rig.check(
        "a rapid off and on leaves one complete, checked download and no part",
        ready && found == wanted,
        format!("ready {ready}, files {left:?}"),
    );
}

pub(crate) fn choice_survives_a_network_failure(rig: &mut Rig) {
    let models = models_dir(&rig.data_dir);
    let previous = ModelPreset::Standard.spec();
    let kept = models.join(previous.file);
    let _ = fs::create_dir_all(&models);
    let planted = File::create(&kept).and_then(|file| file.set_len(previous.bytes));
    unsafe {
        std::env::set_var("HTTPS_PROXY", PROXY_NOWHERE);
        std::env::set_var("ALL_PROXY", PROXY_NOWHERE);
    }
    let before = rig.attempts.lock().map_or(0, |attempts| attempts.len());
    rig.apply(Setting::Model(ModelPreset::Large));
    std::thread::sleep(FAILURE_SETTLES);
    let attempts: Vec<_> = rig
        .attempts
        .lock()
        .map(|attempts| attempts[before..].to_vec())
        .unwrap_or_default();
    unsafe {
        std::env::remove_var("HTTPS_PROXY");
        std::env::remove_var("ALL_PROXY");
    }
    let _ = fs::remove_file(&kept);
    rig.check(
        "the previous model is on disk to fall back to",
        planted.is_ok(),
        format!("{planted:?}"),
    );
    rig.check(
        "the new model's download really fails (host unreachable)",
        attempts
            .first()
            .is_some_and(|(preset, error)| *preset == ModelPreset::Large && error.is_some()),
        format!("{attempts:?}"),
    );
    rig.check(
        "a network error keeps the chosen model and does not switch back",
        attempts.len() == 1,
        format!("{attempts:?}"),
    );
    rig.apply(Setting::Model(ModelPreset::Standard));
    std::thread::sleep(SETTLES);
}

pub(crate) fn damaged_download_keeps_the_choice(rig: &mut Rig) {
    let models = models_dir(&rig.data_dir);
    let previous = ModelPreset::Standard.spec();
    let kept = models.join(previous.file);
    let _ = fs::create_dir_all(&models);
    let planted = File::create(&kept).and_then(|file| file.set_len(previous.bytes));
    if let Ok(mut served) = DAMAGED_SERVER.lock() {
        *served = Some(serve_damaged_file(Duration::ZERO));
    }
    let before = rig.attempts.lock().map_or(0, |attempts| attempts.len());
    rig.apply(Setting::Model(ModelPreset::Large));
    std::thread::sleep(FAILURE_SETTLES);
    let attempts: Vec<_> = rig
        .attempts
        .lock()
        .map(|attempts| attempts[before..].to_vec())
        .unwrap_or_default();
    if let Ok(mut served) = DAMAGED_SERVER.lock() {
        *served = None;
    }
    let left = names(&models);
    let _ = fs::remove_file(&kept);
    rig.check(
        "the previous model is on disk to fall back to",
        planted.is_ok(),
        format!("{planted:?}"),
    );
    rig.check(
        "the served file is damaged and the checksum catches it",
        attempts.first().is_some_and(|(preset, error)| {
            *preset == ModelPreset::Large
                && error
                    .as_deref()
                    .is_some_and(|message| message.contains("checksum mismatch"))
        }),
        format!("{attempts:?}"),
    );
    rig.check(
        "a damaged download keeps the chosen model and does not switch back",
        attempts.len() == 1,
        format!("{attempts:?}"),
    );
    rig.check(
        "a damaged download leaves no part behind for Retry to trip over",
        !left.iter().any(|name| name.ends_with(PART_SUFFIX)),
        format!("{left:?}"),
    );
    rig.apply(Setting::Model(ModelPreset::Standard));
    std::thread::sleep(SETTLES);
}

pub(crate) fn model_swap_keeps_answering(rig: &mut Rig) {
    let attempted = |rig: &Rig| rig.attempts.lock().map_or(0, |attempts| attempts.len());
    if let Ok(mut served) = DAMAGED_SERVER.lock() {
        *served = Some(serve_damaged_file(SLOW_PIECE_GAP));
    }
    let before = attempted(rig);
    rig.apply(Setting::Model(ModelPreset::Large));
    let field = rig.a;
    let started = Instant::now();
    let shown = rig.suggestion_for(field, &PROSE, 1);
    let still_downloading = attempted(rig) == before;
    rig.check(
        "the working model keeps suggesting while the new model downloads",
        shown.is_some() && still_downloading,
        format!(
            "{shown:?} after {:?}, download still running {still_downloading}",
            started.elapsed()
        ),
    );
    let finished = wait_until(DOWNLOAD_FINISHES, || attempted(rig) > before);
    if let Ok(mut served) = DAMAGED_SERVER.lock() {
        *served = None;
    }
    rig.check(
        "the new model's download ends on its own after the suggestions",
        finished,
        String::new(),
    );
    rig.apply(Setting::Model(ModelPreset::Standard));
    std::thread::sleep(SETTLES);
}

pub(crate) fn unloadable_model_falls_back(rig: &mut Rig) {
    let models = models_dir(&rig.data_dir);
    let (previous, broken) = (ModelPreset::Standard.spec(), ModelPreset::Large.spec());
    let _ = fs::create_dir_all(&models);
    let planted = [previous, broken]
        .map(|spec| File::create(models.join(spec.file)).and_then(|file| file.set_len(spec.bytes)));
    rig.apply(Setting::Model(ModelPreset::Standard));
    std::thread::sleep(SETTLES);
    let before = rig.attempts.lock().map_or(0, |attempts| attempts.len());
    rig.apply(Setting::Model(ModelPreset::Large));
    std::thread::sleep(FAILURE_SETTLES);
    let attempts: Vec<_> = rig
        .attempts
        .lock()
        .map(|attempts| attempts[before..].to_vec())
        .unwrap_or_default();
    for spec in [previous, broken] {
        let _ = fs::remove_file(models.join(spec.file));
    }
    rig.check(
        "both model files are on disk, the new one is not a real model",
        planted.iter().all(Result::is_ok),
        format!("{planted:?}"),
    );
    rig.check(
        "a model file that cannot be loaded falls back to the last working model",
        attempts == [(ModelPreset::Large, None), (ModelPreset::Standard, None)],
        format!("{attempts:?}"),
    );
}

pub(crate) fn answer_dialog(title: PCWSTR, button: i32) -> bool {
    let Ok(dialog) = (unsafe { FindWindowW(DIALOG_CLASS, title) }) else {
        return false;
    };
    unsafe { PostMessageW(Some(dialog), WM_COMMAND, WPARAM(button as usize), LPARAM(0)).is_ok() }
}

pub(crate) fn erase_during_a_download(rig: &mut Rig) {
    let dir = rig.data_dir.join(SPEECH_FOLDER);
    set_dictation(rig, false);
    std::thread::sleep(Duration::from_millis(500));
    let _ = fs::remove_dir_all(&dir);
    slow_network(SLOW_BYTES_PER_SECOND);
    set_dictation(rig, true);
    let started = wait_until(DOWNLOAD_STARTS, || has_part_with_bytes(&dir));
    rig.check(
        "the speech download is running with a part open",
        started,
        format!("{:?}", names(&dir)),
    );
    rig.inbox.post(Inbound::Ui(UiEvent::DeleteData));
    let asked = wait_until(Duration::from_secs(10), || {
        answer_dialog(w!("Delete model and data"), IDYES.0)
    });
    rig.check("Delete model and data asks first", asked, String::new());
    let complained = Cell::new(false);
    let left_behind = || {
        let mut left = names(&rig.data_dir);
        left.retain(|name| name != SETTINGS_FILE);
        left
    };
    let emptied = wait_until(ERASE_FINISHES, || {
        complained.set(complained.get() | answer_dialog(w!("Pith"), IDOK.0));
        left_behind().is_empty()
    });
    std::thread::sleep(Duration::from_secs(2));
    normal_network();
    let left = left_behind();
    rig.check(
        "erasing during a download leaves only the settings file",
        emptied && left.is_empty(),
        format!("{left:?}"),
    );
    rig.check(
        "erasing during a download reports nothing in use",
        !complained.get(),
        String::new(),
    );
}
