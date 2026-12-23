use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use pith_core::ModelSpec;
use pith_core::{Config, Meter, ModelPreset, Transfer, log};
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
const WEB_PAGE: &str = "text/html";
const CONTENT_RANGE_UNIT: &str = "bytes ";
const PARTIAL_CONTENT: u16 = 206;
const REQUEST_TIMEOUT: u16 = 408;
const TOO_EARLY: u16 = 425;
const TOO_MANY_REQUESTS: u16 = 429;
const SERVER_ERRORS: std::ops::RangeInclusive<u16> = 500..=599;
const MODELS_FOLDER: &str = "models";
const RANGE_NOT_SATISFIABLE: u16 = 416;
const OFFLINE: &str = "Could not reach Hugging Face. Check your internet connection, then retry.";
const DROPPED: &str = "The connection dropped. Retry to continue where it stopped.";
const STALLED: &str = "The connection stopped sending data. Retry to continue where it stopped.";
const DISK_FULL: &str =
    "There is not enough free disk space for the model. Free some space, then retry.";
const UNTRUSTED: &str = "Pith could not verify the secure connection to Hugging Face. A work network that inspects traffic can cause this. Ask your IT team to allow it, or choose a model file you already have.";
const SPARE_BYTES: u64 = 100_000_000;
const BYTES_PER_MB: u64 = 1_000_000;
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

static MODEL_FILES: Mutex<()> = Mutex::new(());

pub(crate) const fn model_file(
    file: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
) -> ModelSpec {
    ModelSpec {
        file,
        url,
        bytes,
        sha256,
    }
}

fn exclusive<T>(work: impl FnOnce() -> T) -> T {
    let _held = MODEL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
    work()
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(MODELS_FOLDER)
}

#[derive(Clone, Debug)]
pub struct Folders {
    config: PathBuf,
    data: PathBuf,
}

impl Folders {
    pub fn new(config: PathBuf, data: PathBuf) -> Self {
        Self { config, data }
    }

    pub fn models(&self, config: &Config) -> PathBuf {
        match &config.models_dir {
            Some(dir) => self.config.join(dir),
            None => models_dir(&self.data),
        }
    }
}

pub fn find_local(dir: &Path, spec: &ModelSpec) -> Option<PathBuf> {
    let path = dir.join(spec.file);
    fs::metadata(&path)
        .is_ok_and(|m| m.len() == spec.bytes)
        .then_some(path)
}

pub fn downloaded(dir: &Path) -> Vec<ModelPreset> {
    ModelPreset::ALL
        .into_iter()
        .filter(|preset| find_local(dir, preset.spec()).is_some())
        .collect()
}

pub fn partly_downloaded(dir: &Path) -> Vec<ModelPreset> {
    ModelPreset::ALL
        .into_iter()
        .filter(|preset| {
            fs::metadata(partial_path(preset.spec(), dir)).is_ok_and(|m| m.is_file() && m.len() > 0)
        })
        .collect()
}

pub fn remove_model(dir: &Path, spec: &ModelSpec) -> io::Result<()> {
    exclusive(|| {
        for path in [dir.join(spec.file), partial_path(spec, dir)] {
            match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    })
}

pub fn partial_path(spec: &ModelSpec, dir: &Path) -> PathBuf {
    let tag = spec.sha256.get(..PARTIAL_TAG_CHARS).unwrap_or(spec.sha256);
    dir.join(format!("{}.{}.part", spec.file, tag))
}

struct Fault {
    message: String,
    keep_partial: bool,
    retry_automatically: bool,
}

impl From<Fault> for Failure {
    fn from(fault: Fault) -> Self {
        if fault.retry_automatically {
            Failure::download(fault.message)
        } else {
            Failure::damaged(fault.message)
        }
    }
}

impl Fault {
    fn resumable(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            keep_partial: true,
            retry_automatically: true,
        }
    }

    fn halted(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            keep_partial: true,
            retry_automatically: false,
        }
    }

    fn damaged(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            keep_partial: false,
            retry_automatically: false,
        }
    }
}

fn stop_if_cancelled(cancelled: &dyn Fn() -> bool) -> Result<(), Fault> {
    if cancelled() {
        return Err(Fault::resumable(CANCELLED));
    }
    Ok(())
}

fn disk_fault(error: io::Error) -> Fault {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Fault::halted(DISK_FULL),
        io::ErrorKind::PermissionDenied => Fault::resumable(NOT_ALLOWED),
        _ => Fault::resumable(error.to_string()),
    }
}

fn wrapped(error: &io::Error) -> Option<&ureq::Error> {
    error.get_ref()?.downcast_ref::<ureq::Error>()
}

fn read_fault(error: io::Error) -> Fault {
    match wrapped(&error) {
        Some(ureq::Error::Timeout(_)) => return Fault::resumable(STALLED),
        Some(ureq::Error::BodyExceedsLimit(_)) => return Fault::damaged(WRONG_SIZE),
        _ => {}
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
        ureq::Error::StatusCode(code) => Fault::halted(format!(
            "Hugging Face refused the download (error {code}). The model file may have moved, so check for a newer Pith."
        )),
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => Fault::halted(UNTRUSTED),
        ureq::Error::Io(error) if error.kind() == io::ErrorKind::InvalidData => {
            Fault::halted(UNTRUSTED)
        }
        ureq::Error::Io(_)
        | ureq::Error::Timeout(_)
        | ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed => Fault::resumable(OFFLINE),
        other => Fault::resumable(format!("The download failed: {other}")),
    }
}

pub(crate) fn is_intact(
    path: &Path,
    spec: &ModelSpec,
    cancelled: &dyn Fn() -> bool,
) -> Result<bool, Failure> {
    let mut hasher = Sha256::new();
    hash_saved(path, &mut hasher, cancelled)?;
    Ok(verify(spec, spec.bytes, hasher).is_ok())
}

pub fn files_ready(dir: &Path, files: &[ModelSpec]) -> bool {
    files.iter().all(|spec| find_local(dir, spec).is_some())
}

pub fn files_bytes(files: &[ModelSpec]) -> u64 {
    files.iter().map(|spec| spec.bytes).sum()
}

pub fn download_files(
    files: &[ModelSpec],
    dir: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<(), Failure> {
    let total = files_bytes(files);
    let mut finished = 0;
    for spec in files {
        if find_local(dir, spec).is_none() {
            download(spec, dir, cancelled, &|transfer| {
                progress(Transfer {
                    done: finished + transfer.done,
                    total,
                    bytes_per_second: transfer.bytes_per_second,
                });
            })?;
        }
        finished += spec.bytes;
    }
    Ok(())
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
    stop_if_cancelled(cancelled)?;
    fs::create_dir_all(dir).map_err(|e| Failure::from(disk_fault(e)))?;
    let target = dir.join(spec.file);
    let partial = partial_path(spec, dir);
    let agent = agent(idle);
    let result = fetch(spec, &agent, &partial, cancelled, progress)
        .and_then(|()| keep_unless_cancelled(&partial, &target, cancelled));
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
        .tls_config(crate::trust::tls())
        .timeout_per_read(Some(idle))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .build()
        .into()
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
        stop_if_cancelled(cancelled)?;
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

fn is_web_page(response: &Response<ureq::Body>) -> bool {
    response
        .body()
        .mime_type()
        .is_some_and(|kind| kind.eq_ignore_ascii_case(WEB_PAGE))
}

fn accepted_start(
    response: &Response<ureq::Body>,
    spec: &ModelSpec,
    asked: u64,
) -> Result<u64, Fault> {
    let length = response.body().content_length();
    if response.status().as_u16() != PARTIAL_CONTENT {
        return match length {
            Some(length) if length != spec.bytes => Err(Fault::halted(WRONG_SIZE)),
            None if is_web_page(response) => Err(Fault::halted(WRONG_SIZE)),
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

fn open_unless_cancelled(
    partial: &Path,
    keep: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<File, Fault> {
    exclusive(|| {
        stop_if_cancelled(cancelled)?;
        open_partial(partial, keep).map_err(disk_fault)
    })
}

fn keep_unless_cancelled(
    partial: &Path,
    target: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Fault> {
    exclusive(|| {
        stop_if_cancelled(cancelled)?;
        fs::rename(partial, target).map_err(disk_fault)
    })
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
    stop_if_cancelled(cancelled)?;
    ensure_room(spec, saved, partial)?;
    let mut response = request(spec, agent, saved)?;
    let start = accepted_start(&response, spec, saved)?;
    if start == 0 {
        *hasher = Sha256::new();
    }
    let mut file = open_unless_cancelled(partial, start, cancelled)?;
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(spec.bytes - start)
        .reader();
    let mut meter = Meter::new(spec.bytes, start);
    let clock = Instant::now();
    let mut buffer = vec![0u8; READ_BUFFER];
    let mut written = start;
    loop {
        stop_if_cancelled(cancelled)?;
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

fn ensure_room(spec: &ModelSpec, saved: u64, partial: &Path) -> Result<(), Fault> {
    let needed = (spec.bytes - saved).saturating_add(SPARE_BYTES);
    match partial.parent().and_then(crate::space::free_bytes) {
        Some(free) if free < needed => Err(Fault::halted(format!(
            "There is not enough free disk space for the model. It needs about {} MB more. Free some space, then retry.",
            (needed - free).div_ceil(BYTES_PER_MB)
        ))),
        _ => Ok(()),
    }
}

fn verify(spec: &ModelSpec, written: u64, hasher: Sha256) -> Result<(), Fault> {
    if written < spec.bytes {
        return Err(Fault::resumable(DROPPED));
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
        assert!(Failure::from(Fault::damaged("x")).keeps_model);
        assert!(Failure::from(Fault::resumable("x")).retry_automatically);
    }

    #[test]
    fn the_models_folder_is_the_data_folders_unless_the_settings_name_one() {
        let folders = Folders::new(PathBuf::from("settings"), PathBuf::from("data"));
        let named = |dir: &Path| Config {
            models_dir: Some(dir.to_path_buf()),
            ..Config::default()
        };
        assert_eq!(
            folders.models(&Config::default()),
            Path::new("data").join("models")
        );
        assert_eq!(
            folders.models(&named(Path::new("mine"))),
            Path::new("settings").join("mine")
        );
        assert_eq!(
            folders.models(&named(Path::new("../shared"))),
            Path::new("settings").join("../shared")
        );
        let absolute = std::env::temp_dir().join("pith models");
        assert_eq!(folders.models(&named(&absolute)), absolute);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pith-models-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_complete(dir: &Path, preset: ModelPreset) {
        let spec = preset.spec();
        let file = File::create(dir.join(spec.file)).unwrap();
        file.set_len(spec.bytes).unwrap();
    }

    #[test]
    fn only_complete_files_count_as_downloaded() {
        let dir = scratch("listed");
        assert!(downloaded(&dir).is_empty());
        write_complete(&dir, ModelPreset::Standard);
        write_complete(&dir, ModelPreset::Qwen35Large);
        fs::write(dir.join(ModelPreset::Granite4.spec().file), b"cut short").unwrap();
        fs::write(partial_path(ModelPreset::Large.spec(), &dir), b"part").unwrap();
        assert_eq!(
            downloaded(&dir),
            [ModelPreset::Standard, ModelPreset::Qwen35Large]
        );
        assert!(downloaded(&dir.join("absent")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_half_finished_download_is_listed_until_it_is_removed() {
        let dir = scratch("partly");
        assert!(partly_downloaded(&dir).is_empty());
        let (cut, whole) = (ModelPreset::Large, ModelPreset::Standard);
        fs::write(partial_path(cut.spec(), &dir), b"part").unwrap();
        write_complete(&dir, whole);
        fs::write(dir.join(ModelPreset::Granite4.spec().file), b"not a part").unwrap();
        fs::write(dir.join("notes.part"), b"other").unwrap();
        assert_eq!(partly_downloaded(&dir), [cut]);
        assert!(partly_downloaded(&dir.join("absent")).is_empty());
        remove_model(&dir, cut.spec()).unwrap();
        assert!(partly_downloaded(&dir).is_empty());
        assert!(dir.join(whole.spec().file).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_a_model_takes_its_file_and_partial_and_nothing_else() {
        let dir = scratch("removed");
        let (gone, kept) = (ModelPreset::Standard, ModelPreset::Granite4);
        for preset in [gone, kept] {
            write_complete(&dir, preset);
            fs::write(partial_path(preset.spec(), &dir), b"part").unwrap();
        }
        remove_model(&dir, gone.spec()).unwrap();
        assert!(!dir.join(gone.spec().file).exists());
        assert!(!partial_path(gone.spec(), &dir).exists());
        assert!(dir.join(kept.spec().file).exists());
        assert!(partial_path(kept.spec(), &dir).exists());
        remove_model(&dir, gone.spec()).unwrap();
        remove_model(&dir.join("absent"), gone.spec()).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_that_was_cancelled_never_brings_back_a_model_that_was_deleted() {
        let dir = scratch("raced");
        let spec = ModelPreset::Granite4.spec();
        let (partial, target) = (partial_path(spec, &dir), dir.join(spec.file));
        fs::write(&partial, b"part").unwrap();
        remove_model(&dir, spec).unwrap();
        assert!(open_unless_cancelled(&partial, 0, &|| true).is_err());
        assert!(!partial.exists());
        fs::write(&partial, b"whole").unwrap();
        remove_model(&dir, spec).unwrap();
        assert!(keep_unless_cancelled(&partial, &target, &|| true).is_err());
        assert!(!partial.exists() && !target.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_finished_download_that_was_cancelled_keeps_its_part_for_the_next_try() {
        let dir = scratch("late");
        let spec = ModelPreset::Granite4.spec();
        let (partial, target) = (partial_path(spec, &dir), dir.join(spec.file));
        fs::write(&partial, b"whole").unwrap();
        assert!(keep_unless_cancelled(&partial, &target, &|| true).is_err());
        assert!(partial.exists() && !target.exists());
        assert!(keep_unless_cancelled(&partial, &target, &|| false).is_ok());
        assert!(target.exists() && !partial.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_model_that_cannot_be_removed_reports_the_error() {
        let dir = scratch("stuck");
        let spec = ModelPreset::Granite4.spec();
        fs::create_dir(dir.join(spec.file)).unwrap();
        assert!(remove_model(&dir, spec).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
