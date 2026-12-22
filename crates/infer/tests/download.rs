use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use pith_core::{ModelPreset, Transfer};
use pith_infer::{Failure, ModelSpec, download, download_with_idle_limit, partial_path};
use sha2::{Digest, Sha256};

const SIZE: usize = 600_000;
const KEPT: usize = 100_000;
const CUT_AFTER: usize = 200_000;
const FILE: &str = "tiny.gguf";
const IDLE_LIMIT: Duration = Duration::from_millis(800);
const STALL_HOLD: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
enum Plan {
    Serve,
    Ignore,
    Cut(usize),
    Stall(usize),
    Status(u16),
    WrongStart,
}

fn content() -> Vec<u8> {
    (0..SIZE).map(|i| (i * 31 % 251) as u8).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn spec(url: String, sha256: String, bytes: usize) -> ModelSpec {
    let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    ModelSpec {
        file: FILE,
        url: leak(url),
        bytes: bytes as u64,
        sha256: leak(sha256),
    }
}

fn good_sha() -> String {
    hex(&Sha256::digest(content()))
}

struct Server {
    url: String,
    asked: Arc<Mutex<Vec<Option<u64>>>>,
    handle: JoinHandle<()>,
}

impl Server {
    fn finish(self) -> Vec<Option<u64>> {
        self.handle.join().unwrap();
        self.asked.lock().unwrap().clone()
    }
}

fn read_request(stream: &mut TcpStream) -> Option<u64> {
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        seen.push(byte[0]);
    }
    let text = String::from_utf8(seen).unwrap();
    text.lines()
        .find_map(|line| {
            line.strip_prefix("range: bytes=")
                .or(line.strip_prefix("Range: bytes="))
        })
        .and_then(|rest| rest.trim_end_matches('-').parse().ok())
}

fn answer(stream: &mut TcpStream, plan: Plan, from: Option<u64>) {
    let body = content();
    let start = from.unwrap_or(0) as usize;
    let partial = from.is_some() && !matches!(plan, Plan::Ignore);
    let (head, payload) = match plan {
        Plan::Status(code) => (
            format!("HTTP/1.1 {code} Error\r\nContent-Length: 0\r\n\r\n"),
            Vec::new(),
        ),
        Plan::Ignore => (
            format!("HTTP/1.1 200 OK\r\nContent-Length: {SIZE}\r\n\r\n"),
            body,
        ),
        _ if partial => {
            let first = if matches!(plan, Plan::WrongStart) {
                start + 1
            } else {
                start
            };
            (
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {first}-{}/{SIZE}\r\nContent-Length: {}\r\n\r\n",
                    SIZE - 1,
                    SIZE - start
                ),
                body[start..].to_vec(),
            )
        }
        _ => (
            format!("HTTP/1.1 200 OK\r\nContent-Length: {SIZE}\r\n\r\n"),
            body,
        ),
    };
    let payload = match plan {
        Plan::Cut(limit) | Plan::Stall(limit) => payload[..limit.min(payload.len())].to_vec(),
        _ => payload,
    };
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&payload);
    if matches!(plan, Plan::Stall(_)) {
        std::thread::sleep(STALL_HOLD);
    }
}

fn serve(plans: &[Plan]) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/{FILE}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let plans = plans.to_vec();
    let handle = std::thread::spawn(move || {
        for plan in plans {
            let (mut stream, _) = listener.accept().unwrap();
            let from = read_request(&mut stream);
            log.lock().unwrap().push(from);
            answer(&mut stream, plan, from);
        }
    });
    Server { url, asked, handle }
}

struct Folder(PathBuf);

impl std::ops::Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn folder(name: &str) -> Folder {
    let dir = std::env::temp_dir().join(format!("pith-download-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Folder(dir)
}

fn run(spec: &ModelSpec, dir: &Path) -> (Result<PathBuf, Failure>, Vec<Transfer>) {
    let seen = Mutex::new(Vec::new());
    let result = download(spec, dir, &|| false, &|transfer| {
        seen.lock().unwrap().push(transfer)
    });
    (result, seen.into_inner().unwrap())
}

fn save_prefix(spec: &ModelSpec, dir: &Path, length: usize) {
    fs::write(partial_path(spec, dir), &content()[..length]).unwrap();
}

#[test]
fn a_fresh_download_is_checked_renamed_and_reports_progress() {
    let dir = folder("fresh");
    let server = serve(&[Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let (result, seen) = run(&spec, &dir);
    let path = result.unwrap();
    assert_eq!(fs::read(path).unwrap(), content());
    assert!(!partial_path(&spec, &dir).exists());
    assert_eq!(seen.first().map(|t| t.done), Some(0));
    assert!(seen.last().unwrap().is_complete());
    assert_eq!(server.finish(), [None]);
}

#[test]
fn a_dropped_connection_keeps_the_part_and_the_next_try_resumes() {
    let dir = folder("resume");
    let server = serve(&[Plan::Cut(CUT_AFTER), Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let (first, _) = run(&spec, &dir);
    assert!(first.unwrap_err().message.contains("connection dropped"));
    let kept = fs::metadata(partial_path(&spec, &dir)).unwrap().len();
    assert_eq!(kept, CUT_AFTER as u64);
    let (second, seen) = run(&spec, &dir);
    assert_eq!(fs::read(second.unwrap()).unwrap(), content());
    assert_eq!(seen.first().map(|t| t.done), Some(kept));
    assert_eq!(server.finish(), [None, Some(kept)]);
}

#[test]
fn a_server_that_ignores_the_range_restarts_from_zero() {
    let dir = folder("ignore");
    let server = serve(&[Plan::Ignore]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    save_prefix(&spec, &dir, KEPT);
    let (result, _) = run(&spec, &dir);
    assert_eq!(fs::read(result.unwrap()).unwrap(), content());
    assert_eq!(server.finish(), [Some(KEPT as u64)]);
}

#[test]
fn a_part_from_the_wrong_offset_is_refused_and_thrown_away() {
    let dir = folder("wrong-start");
    let server = serve(&[Plan::WrongStart]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    save_prefix(&spec, &dir, KEPT);
    let (result, _) = run(&spec, &dir);
    assert!(result.unwrap_err().message.contains("different part"));
    assert!(!partial_path(&spec, &dir).exists());
    server.finish();
}

#[test]
fn a_wrong_checksum_is_reported_as_damaged_and_nothing_is_kept() {
    let dir = folder("damaged");
    let server = serve(&[Plan::Serve]);
    let spec = spec(server.url.clone(), "0".repeat(64), SIZE);
    let (result, _) = run(&spec, &dir);
    let failure = result.unwrap_err();
    assert!(failure.message.contains("checksum mismatch"));
    assert!(!failure.retry_automatically);
    assert!(!partial_path(&spec, &dir).exists());
    assert!(!dir.join(FILE).exists());
    server.finish();
}

#[test]
fn a_part_longer_than_the_model_is_dropped_and_the_download_starts_over() {
    let dir = folder("long");
    let server = serve(&[Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    fs::write(partial_path(&spec, &dir), vec![7u8; SIZE + 10]).unwrap();
    let (result, _) = run(&spec, &dir);
    assert_eq!(fs::read(result.unwrap()).unwrap(), content());
    assert_eq!(server.finish(), [None]);
}

#[test]
fn a_complete_part_is_checked_without_asking_the_server() {
    let dir = folder("complete");
    let spec = spec("http://127.0.0.1:1/unused".into(), good_sha(), SIZE);
    save_prefix(&spec, &dir, SIZE);
    let (result, seen) = run(&spec, &dir);
    assert_eq!(fs::read(result.unwrap()).unwrap(), content());
    assert_eq!(seen.len(), 1);
}

#[test]
fn server_errors_and_a_missing_network_give_plain_messages_and_keep_the_part() {
    let dir = folder("errors");
    let server = serve(&[Plan::Status(503)]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    save_prefix(&spec, &dir, KEPT);
    let (result, _) = run(&spec, &dir);
    assert_eq!(
        result.unwrap_err().message,
        "Hugging Face is busy or down (error 503). Try again in a few minutes."
    );
    assert_eq!(
        fs::metadata(partial_path(&spec, &dir)).unwrap().len(),
        KEPT as u64
    );
    server.finish();
    let closed = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/{FILE}", listener.local_addr().unwrap())
    };
    let offline = ModelSpec {
        url: Box::leak(closed.into_boxed_str()),
        ..spec
    };
    let (result, _) = run(&offline, &dir);
    assert!(
        result
            .unwrap_err()
            .message
            .starts_with("Could not reach Hugging Face")
    );
}

#[test]
fn a_416_throws_the_part_away() {
    let dir = folder("range");
    let server = serve(&[Plan::Status(416)]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    save_prefix(&spec, &dir, KEPT);
    let (result, _) = run(&spec, &dir);
    assert!(
        result
            .unwrap_err()
            .message
            .contains("could not be continued")
    );
    assert!(!partial_path(&spec, &dir).exists());
    server.finish();
}

#[test]
fn cancelling_stops_the_download_and_keeps_what_was_saved() {
    let dir = folder("cancel");
    let server = serve(&[Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let checks = Mutex::new(0);
    let result = download(
        &spec,
        &dir,
        &|| {
            let mut count = checks.lock().unwrap();
            *count += 1;
            *count > 5
        },
        &|_| {},
    );
    assert_eq!(result.unwrap_err().message, "download cancelled");
    assert!(fs::metadata(partial_path(&spec, &dir)).unwrap().len() > 0);
    drop(server);
}

#[test]
fn a_connection_that_goes_silent_fails_after_the_idle_limit_and_keeps_the_part() {
    let dir = folder("stall");
    let server = serve(&[Plan::Stall(CUT_AFTER), Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let first = download_with_idle_limit(&spec, &dir, IDLE_LIMIT, &|| false, &|_| {});
    assert!(first.unwrap_err().message.contains("stopped sending data"));
    let kept = fs::metadata(partial_path(&spec, &dir)).unwrap().len();
    assert_eq!(kept, CUT_AFTER as u64);
    let (second, _) = run(&spec, &dir);
    assert_eq!(fs::read(second.unwrap()).unwrap(), content());
    assert_eq!(server.finish(), [None, Some(kept)]);
}

#[test]
fn starting_a_download_keeps_every_other_part_and_file_in_the_folder() {
    let dir = folder("sweep");
    let server = serve(&[Plan::Serve]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let other_model = partial_path(ModelPreset::Large.spec(), &dir);
    let stranger = dir.join("Other-Model.gguf.12345678.part");
    let old_format = dir.join("Old-Model.gguf.part");
    let model = dir.join("Finished-Model.gguf");
    let browser = dir.join("movie.mp4.part");
    let kept = [&other_model, &stranger, &old_format, &model, &browser];
    for path in kept {
        fs::write(path, b"x").unwrap();
    }
    let (result, _) = run(&spec, &dir);
    result.unwrap();
    for path in kept {
        assert_eq!(fs::read(path).unwrap(), b"x", "{}", path.display());
    }
    server.finish();
}

#[test]
fn cancelling_while_the_saved_part_is_checked_keeps_it() {
    let dir = folder("cancel-hash");
    let spec = spec("http://127.0.0.1:1/unused".into(), good_sha(), SIZE);
    save_prefix(&spec, &dir, KEPT);
    let result = download(&spec, &dir, &|| true, &|_| {});
    assert_eq!(result.unwrap_err().message, "download cancelled");
    assert_eq!(
        fs::metadata(partial_path(&spec, &dir)).unwrap().len(),
        KEPT as u64
    );
}

#[test]
fn a_refused_file_is_not_retried_by_itself_but_a_busy_server_is() {
    let dir = folder("refused");
    let server = serve(&[Plan::Status(404), Plan::Status(429)]);
    let spec = spec(server.url.clone(), good_sha(), SIZE);
    let (missing, _) = run(&spec, &dir);
    let missing = missing.unwrap_err();
    assert!(missing.message.contains("error 404") && !missing.message.contains("few minutes"));
    assert!(!missing.retry_automatically);
    let (busy, _) = run(&spec, &dir);
    let busy = busy.unwrap_err();
    assert!(busy.message.contains("few minutes") && busy.retry_automatically);
    server.finish();
}

#[test]
fn a_model_larger_than_the_free_space_is_refused_before_any_request() {
    let dir = folder("room");
    let server = serve(&[]);
    let spec = spec(server.url.clone(), good_sha(), usize::MAX / 2);
    let (result, _) = run(&spec, &dir);
    let refused = result.unwrap_err();
    assert!(
        refused
            .message
            .starts_with("There is not enough free disk space")
    );
    assert!(!refused.retry_automatically);
    assert!(!partial_path(&spec, &dir).exists());
    assert_eq!(server.finish(), Vec::<Option<u64>>::new());
}
