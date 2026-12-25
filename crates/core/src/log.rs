use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::Completion;
use crate::civil::iso_utc_millis;
use crate::redact::HIDDEN;

struct Sink {
    file: File,
    written: u64,
}

static SINK: OnceLock<Mutex<Sink>> = OnceLock::new();
static PATH: OnceLock<PathBuf> = OnceLock::new();
static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ON_PANIC: OnceLock<fn()> = OnceLock::new();
pub const LOG_FILE: &str = "pith.log";
const MAX_DISTINCT_LINES: usize = 256;
const MAX_APP_NOTES: usize = 128;
const TAIL_BYTES: u64 = 64 * 1024;
const MAX_LOG_BYTES: u64 = 1 << 20;

pub fn init_log(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let known = std::fs::metadata(path).map_or(0, |m| m.len());
    let keep = known < MAX_LOG_BYTES;
    if let Ok(file) = open_sink(path, keep) {
        let written = if keep { known } else { 0 };
        let _ = PATH.set(path.to_path_buf());
        let _ = SINK.set(Mutex::new(Sink { file, written }));
    }
}

fn open_sink(path: &Path, keep: bool) -> std::io::Result<File> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .append(keep)
        .truncate(!keep)
        .open(path)
}

impl Sink {
    fn write(&mut self, bytes: &[u8]) {
        let size = bytes.len() as u64;
        if self.written + size > MAX_LOG_BYTES
            && let Some(path) = PATH.get()
            && let Ok(file) = open_sink(path, false)
        {
            self.file = file;
            self.written = 0;
            for note in app_notes() {
                let entry = stamped(&note);
                if self.file.write_all(entry.as_bytes()).is_ok() {
                    self.written += entry.len() as u64;
                }
            }
        }
        if self.file.write_all(bytes).is_ok() {
            self.written += size;
        }
    }
}

pub fn log_panics() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let place = info.location().map_or_else(
            || "an unknown place".to_string(),
            |at| format!("{}:{}", at.file(), at.line()),
        );
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map_or(HIDDEN, |text| *text);
        log(&format!(
            "panic on {name} at {place}: {}",
            message.replace('\n', " ")
        ));
        if let Some(after) = ON_PANIC.get() {
            after();
        }
    }));
}

pub fn after_panic(handler: fn()) {
    let _ = ON_PANIC.set(handler);
}

pub fn current_log() -> Option<&'static Path> {
    PATH.get().map(PathBuf::as_path)
}

pub fn log_tail(path: &Path, count: usize) -> Vec<String> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let start = file
        .metadata()
        .map_or(0, |meta| meta.len().saturating_sub(TAIL_BYTES));
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let whole = text.lines().skip(usize::from(start > 0));
    let lines: Vec<&str> = whole.collect();
    let from = lines.len().saturating_sub(count);
    lines[from..].iter().map(|line| line.to_string()).collect()
}

fn stamped(line: &str) -> String {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{} {line}\n", iso_utc_millis(since_epoch))
}

pub fn log(line: &str) {
    let entry = stamped(line);
    let _ = std::io::stderr().write_all(entry.as_bytes());
    if let Some(sink) = SINK.get()
        && let Ok(mut sink) = sink.lock()
    {
        sink.write(entry.as_bytes());
    }
}

pub fn log_once(line: &str) {
    let fresh = SEEN
        .get_or_init(Mutex::default)
        .lock()
        .is_ok_and(|mut seen| seen.len() < MAX_DISTINCT_LINES && seen.insert(line.to_string()));
    if fresh {
        log(line);
    }
}

pub fn log_app(line: &str) {
    if let Ok(mut notes) = NOTES.lock()
        && notes.len() < MAX_APP_NOTES
        && !notes.iter().any(|known| known == line)
    {
        notes.push(line.to_string());
    }
    log_once(line);
}

pub fn app_notes() -> Vec<String> {
    NOTES.lock().map(|notes| notes.clone()).unwrap_or_default()
}

pub fn log_completion(started: Option<Instant>, result: &Result<Completion, String>) {
    match (started, result) {
        (Some(started), Ok(completion)) => log(&format!(
            "completion {} ms, {} tokens, {} prompt tokens, logprob {}, {:?}",
            started.elapsed().as_millis(),
            completion.tokens,
            completion.prompt_tokens_evaluated,
            completion.logprob_label(),
            completion.stop
        )),
        (_, Err(error)) => log(&format!("completion error: {error}")),
        (None, Ok(_)) => {}
    }
}
