use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pith_core::{Meter, ModelPreset, Transfer, log};
use sha2::{Digest, Sha256};
use ureq::http::Response;

use crate::Failure;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const READ_BUFFER: usize = 1 << 16;
const PARTIAL_TAG_CHARS: usize = 8;
const RANGE_HEADER: &str = "Range";
const CONTENT_RANGE_HEADER: &str = "Content-Range";
const RANGE_UNIT: &str = "bytes=";
const CONTENT_RANGE_UNIT: &str = "bytes ";
const PARTIAL_CONTENT: u16 = 206;
const REQUEST_TIMEOUT: u16 = 408;
const TOO_EARLY: u16 = 425;
const TOO_MANY_REQUESTS: u16 = 429;
const SERVER_ERRORS: std::ops::RangeInclusive<u16> = 500..=599;
const PARTIAL_SUFFIX: &str = ".part";
const MODEL_MARK: &str = ".gguf.";
const OVERRUN_PROBE_BYTES: u64 = 1;
const RANGE_NOT_SATISFIABLE: u16 = 416;
const OFFLINE: &str = "Could not reach Hugging Face. Check your internet connection, then retry.";
const DROPPED: &str = "The connection dropped. Retry to continue where it stopped.";
const STALLED: &str = "The connection stopped sending data. Retry to continue where it stopped.";
const DISK_FULL: &str =
    "There is not enough free disk space for the model. Free some space, then retry.";
const DAMAGED: &str =
    "The downloaded model is damaged (checksum mismatch). Retry to download it again.";
const WRONG_SIZE: &str =
    "Hugging Face sent a file of a different size than expected. Retry to download it again.";
const WRONG_PART: &str =
    "Hugging Face sent a different part of the file than asked for. Retry to download it again.";
const UNUSABLE_PART: &str =
    "The saved part of the download could not be continued. Retry to download it again.";
const NOT_ALLOWED: &str = "Pith is not allowed to save the model file. Check the folder permissions or your antivirus, then retry.";
const BUSY_SERVER: &str = "Hugging Face is busy or down";
const CANCELLED: &str = "download cancelled";

pub struct ModelSpec {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub const STANDARD_MODEL: ModelSpec = ModelSpec {
    file: "Qwen3-0.6B-Base.Q4_K_M.gguf",
    url: "https://huggingface.co/mradermacher/Qwen3-0.6B-Base-GGUF/resolve/b8b11a6dbbb14c739e25018f3f77abac860c28f4/Qwen3-0.6B-Base.Q4_K_M.gguf",
    bytes: 396_704_960,
    sha256: "1c728e4fe4abb28cde33b59cd66396e62b2ef755f53db44cdb54e9655b863782",
};

pub const SMALL_MODEL: ModelSpec = ModelSpec {
    file: "SmolLM2-360M.Q4_K_M.gguf",
    url: "https://huggingface.co/QuantFactory/SmolLM2-360M-GGUF/resolve/38cd16bc62ab1b1f0d320be8b518ac2fd80faa88/SmolLM2-360M.Q4_K_M.gguf",
    bytes: 270_589_952,
    sha256: "be3035f2b21abe1038dbb1b9212791353715020bbc71265bde00da129ec320e6",
};

pub const LARGE_MODEL: ModelSpec = ModelSpec {
    file: "Qwen3-1.7B-Base.Q4_K_M.gguf",
    url: "https://huggingface.co/mradermacher/Qwen3-1.7B-Base-GGUF/resolve/7b0494b4ddf6e7aa1ca2da0b2f398be382dd0ea8/Qwen3-1.7B-Base.Q4_K_M.gguf",
    bytes: 1_107_409_024,
    sha256: "8b5d946a169e62dd49444be8858c8a7f06067573de990b2bc19380d3a260b5fa",
};

pub fn preset(model: ModelPreset) -> &'static ModelSpec {
    match model {
        ModelPreset::Small => &SMALL_MODEL,
        ModelPreset::Standard => &STANDARD_MODEL,
        ModelPreset::Large => &LARGE_MODEL,
    }
}

pub fn find_local(dir: &Path, spec: &ModelSpec) -> Option<PathBuf> {
    let path = dir.join(spec.file);
    fs::metadata(&path)
        .is_ok_and(|m| m.len() == spec.bytes)
        .then_some(path)
}

pub fn partial_path(spec: &ModelSpec, dir: &Path) -> PathBuf {
    dir.join(format!(
        "{}.{}.part",
        spec.file,
        &spec.sha256[..PARTIAL_TAG_CHARS]
    ))
}

struct Fault {
    message: String,
    keep_partial: bool,
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        if fault.keep_partial {
            Failure::from(fault.message)
        } else {
            Failure::once(fault.message)
        }
    }
}

impl Fault {
    fn resumable(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            keep_partial: true,
        }
    }

    fn damaged(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            keep_partial: false,
        }
    }
}

fn disk_fault(error: io::Error) -> Fault {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Fault::resumable(DISK_FULL),
        io::ErrorKind::PermissionDenied => Fault::resumable(NOT_ALLOWED),
        _ => Fault::resumable(error.to_string()),
    }
}

fn is_timeout(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .is_some_and(|inner| matches!(inner, ureq::Error::Timeout(_)))
}

fn read_fault(error: io::Error) -> Fault {
    if is_timeout(&error) {
        return Fault::resumable(STALLED);
    }
    match error.kind() {
        io::ErrorKind::TimedOut
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::NotConnected
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::UnexpectedEof => Fault::resumable(DROPPED),
        _ => Fault::resumable(format!("The download stopped: {error}")),
    }
}

fn is_passing_status(code: u16) -> bool {
    [REQUEST_TIMEOUT, TOO_EARLY, TOO_MANY_REQUESTS].contains(&code) || SERVER_ERRORS.contains(&code)
}

fn network_fault(error: ureq::Error) -> Fault {
    match error {
        ureq::Error::StatusCode(RANGE_NOT_SATISFIABLE) => Fault::damaged(UNUSABLE_PART),
        ureq::Error::StatusCode(code) if is_passing_status(code) => Fault::resumable(format!(
            "{BUSY_SERVER} (error {code}). Try again in a few minutes."
        )),
        ureq::Error::StatusCode(code) => Fault::damaged(format!(
            "Hugging Face refused the download (error {code}). The model file may have moved, so check for a newer Pith."
        )),
        ureq::Error::Io(_)
        | ureq::Error::Timeout(_)
        | ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed => Fault::resumable(OFFLINE),
        other => Fault::resumable(format!("The download failed: {other}")),
    }
}

pub fn download(
    spec: &ModelSpec,
    dir: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<PathBuf, Failure> {
    download_with_idle_limit(spec, dir, IDLE_TIMEOUT, cancelled, progress)
}

pub fn download_with_idle_limit(
    spec: &ModelSpec,
    dir: &Path,
    idle: Duration,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<PathBuf, Failure> {
    fs::create_dir_all(dir).map_err(|e| Failure::from(disk_fault(e)))?;
    let target = dir.join(spec.file);
    let partial = partial_path(spec, dir);
    remove_other_partials(dir, &partial);
    let agent = agent(idle);
    let result = fetch(spec, &agent, &partial, cancelled, progress)
        .and_then(|()| fs::rename(&partial, &target).map_err(disk_fault));
    match result {
        Ok(()) => Ok(target),
        Err(fault) => {
            if !fault.keep_partial {
                let _ = fs::remove_file(&partial);
            }
            Err(fault.into())
        }
    }
}

fn agent(idle: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_per_read(Some(idle))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .build()
        .into()
}

fn remove_other_partials(dir: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_model_part = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.contains(MODEL_MARK) && name.ends_with(PARTIAL_SUFFIX));
        if path != keep && is_model_part {
            let _ = fs::remove_file(path);
        }
    }
}

fn saved_length(spec: &ModelSpec, partial: &Path) -> u64 {
    match fs::metadata(partial).map(|meta| meta.len()) {
        Ok(length) if length <= spec.bytes => length,
        Ok(_) => {
            let _ = fs::remove_file(partial);
            0
        }
        Err(_) => 0,
    }
}

fn hash_saved(
    partial: &Path,
    hasher: &mut Sha256,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Fault> {
    let mut file = File::open(partial).map_err(disk_fault)?;
    let mut buffer = vec![0u8; READ_BUFFER];
    loop {
        if cancelled() {
            return Err(Fault::resumable(CANCELLED));
        }
        let read = file.read(&mut buffer).map_err(disk_fault)?;
        if read == 0 {
            return Ok(());
        }
        hasher.update(&buffer[..read]);
    }
}

fn fetch(
    spec: &ModelSpec,
    agent: &ureq::Agent,
    partial: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<(), Fault> {
    let saved = saved_length(spec, partial);
    progress(Transfer::new(saved, spec.bytes));
    let mut hasher = Sha256::new();
    if saved > 0 {
        hash_saved(partial, &mut hasher, cancelled)?;
    }
    let written = if saved < spec.bytes {
        receive(
            spec,
            agent,
            partial,
            saved,
            &mut hasher,
            cancelled,
            progress,
        )?
    } else {
        saved
    };
    verify(spec, written, hasher)
}

fn request(
    spec: &ModelSpec,
    agent: &ureq::Agent,
    from: u64,
) -> Result<Response<ureq::Body>, Fault> {
    let call = agent.get(spec.url);
    let call = if from > 0 {
        call.header(RANGE_HEADER, format!("{RANGE_UNIT}{from}-"))
    } else {
        call
    };
    call.call().map_err(network_fault)
}

fn first_byte(header: &str) -> Option<u64> {
    header
        .strip_prefix(CONTENT_RANGE_UNIT)?
        .split_once('-')?
        .0
        .parse()
        .ok()
}

fn accepted_start(
    response: &Response<ureq::Body>,
    spec: &ModelSpec,
    asked: u64,
) -> Result<u64, Fault> {
    let length = response.body().content_length();
    if response.status().as_u16() != PARTIAL_CONTENT {
        return match length {
            Some(length) if length != spec.bytes => Err(Fault::damaged(WRONG_SIZE)),
            _ => Ok(0),
        };
    }
    let first = response
        .headers()
        .get(CONTENT_RANGE_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(first_byte);
    if first != Some(asked) {
        return Err(Fault::damaged(WRONG_PART));
    }
    match length {
        Some(length) if length != spec.bytes - asked => Err(Fault::damaged(WRONG_SIZE)),
        _ => Ok(asked),
    }
}

fn open_partial(partial: &Path, keep: u64) -> io::Result<File> {
    if keep > 0 {
        OpenOptions::new().append(true).open(partial)
    } else {
        File::create(partial)
    }
}

fn receive(
    spec: &ModelSpec,
    agent: &ureq::Agent,
    partial: &Path,
    saved: u64,
    hasher: &mut Sha256,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<u64, Fault> {
    let mut response = request(spec, agent, saved)?;
    let start = accepted_start(&response, spec, saved)?;
    if start == 0 {
        *hasher = Sha256::new();
    }
    let mut file = open_partial(partial, start).map_err(disk_fault)?;
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(spec.bytes - start + OVERRUN_PROBE_BYTES)
        .reader();
    let mut meter = Meter::new(spec.bytes, start);
    let clock = Instant::now();
    let mut buffer = vec![0u8; READ_BUFFER];
    let mut written = start;
    loop {
        if cancelled() {
            return Err(Fault::resumable(CANCELLED));
        }
        let read = reader.read(&mut buffer).map_err(read_fault)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(disk_fault)?;
        hasher.update(&buffer[..read]);
        written += read as u64;
        if let Some(transfer) = meter.record(clock.elapsed(), written) {
            progress(transfer);
        }
    }
    file.sync_all().map_err(disk_fault)?;
    Ok(written)
}

fn verify(spec: &ModelSpec, written: u64, hasher: Sha256) -> Result<(), Fault> {
    if written < spec.bytes {
        return Err(Fault::resumable(DROPPED));
    }
    if written > spec.bytes {
        return Err(Fault::damaged(WRONG_SIZE));
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != spec.sha256 {
        log(&format!(
            "model checksum {digest}, expected {}",
            spec.sha256
        ));
        return Err(Fault::damaged(DAMAGED));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_errors_get_plain_messages_and_keep_the_part() {
        let rows = [
            (io::ErrorKind::StorageFull, DISK_FULL),
            (io::ErrorKind::QuotaExceeded, DISK_FULL),
            (io::ErrorKind::PermissionDenied, NOT_ALLOWED),
        ];
        for (kind, expected) in rows {
            let fault = disk_fault(io::Error::from(kind));
            assert_eq!(fault.message, expected, "{kind:?}");
            assert!(fault.keep_partial);
        }
        assert_eq!(disk_fault(io::Error::other("odd")).message, "odd");
    }

    #[test]
    fn only_busy_or_timed_out_answers_are_worth_trying_again() {
        for code in [408, 425, 429, 500, 503, 599] {
            assert!(is_passing_status(code), "{code}");
        }
        for code in [400, 401, 403, 404, 410, 416] {
            assert!(!is_passing_status(code), "{code}");
        }
    }

    #[test]
    fn a_damaged_download_is_never_retried_by_itself() {
        assert!(!Failure::from(Fault::damaged("x")).retry_automatically);
        assert!(Failure::from(Fault::resumable("x")).retry_automatically);
    }
}
