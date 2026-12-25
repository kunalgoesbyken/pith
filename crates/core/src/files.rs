use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

use crate::civil::SECONDS_PER_DAY;
use crate::log::log;
use crate::vault::{Vault, VaultError};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
pub(crate) const MIB: usize = 1024 * 1024;

static WRITES: Mutex<()> = Mutex::new(());
static SET_ASIDE: Mutex<Vec<SetAside>> = Mutex::new(Vec::new());

pub struct SetAside {
    pub file: String,
    pub kept: String,
    pub locked: bool,
}

pub fn take_set_aside() -> Vec<SetAside> {
    SET_ASIDE
        .lock()
        .map(|mut set| std::mem::take(&mut *set))
        .unwrap_or_default()
}

fn names(list: &[&SetAside], pick: fn(&SetAside) -> &str) -> String {
    list.iter()
        .map(|aside| pick(aside))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn set_aside_notice(set: &[SetAside]) -> Option<String> {
    let (locked, damaged): (Vec<&SetAside>, Vec<&SetAside>) =
        set.iter().partition(|aside| aside.locked);
    let mut parts = Vec::new();
    if !locked.is_empty() {
        parts.push(format!(
            "Pith could not open {}. It was probably made by another account or on another PC. Pith started empty and kept the old file as {} in its data folder. It is never deleted unless you delete it or use Delete model and data.",
            names(&locked, |aside| &aside.file),
            names(&locked, |aside| &aside.kept),
        ));
    }
    if !damaged.is_empty() {
        parts.push(format!(
            "Pith could not read {}. It is damaged or from another version. Pith started empty and kept the old file as {} in its data folder for {} days, then deletes it.",
            names(&damaged, |aside| &aside.file),
            names(&damaged, |aside| &aside.kept),
            ASIDE_KEPT.as_secs() / SECONDS_PER_DAY,
        ));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

pub(crate) fn exclusive<T>(work: impl FnOnce() -> T) -> T {
    let _held = WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    work()
}

pub fn fnv1a(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

pub(crate) fn fingerprint(key: &str) -> String {
    format!("{:016x}", fnv1a(key.bytes()))
}

pub(crate) fn too_large(what: &str, limit_bytes: usize) -> String {
    format!(
        "{what} is larger than {} MB, so Pith did not read it.",
        limit_bytes / MIB
    )
}

pub(crate) fn check_version(found: u32, current: u32, what: &str) -> Result<(), String> {
    if found > current {
        return Err(format!("unknown {what} version {found}"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Record<T> {
    Kept(T),
    Skipped(IgnoredAny),
}

pub(crate) fn lenient<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let records = Vec::<Record<T>>::deserialize(deserializer)?;
    Ok(records
        .into_iter()
        .filter_map(|record| match record {
            Record::Kept(kept) => Some(kept),
            Record::Skipped(_) => None,
        })
        .collect())
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut named = path.as_os_str().to_owned();
    named.push(suffix);
    PathBuf::from(named)
}

const ASIDE: &str = ".bad";
const LOCKED: &str = ".locked";
const STAGING: &str = ".tmp";
pub(crate) const ASIDE_KEPT: Duration = Duration::from_secs(30 * SECONDS_PER_DAY);
pub(crate) const FUTURE_SLACK: Duration = Duration::from_secs(SECONDS_PER_DAY);

fn numbered(rest: &str) -> bool {
    rest.is_empty()
        || rest
            .strip_prefix('.')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_locked_suffix(rest: &str) -> bool {
    rest.strip_prefix(LOCKED).is_some_and(numbered)
}

fn is_aside_suffix(rest: &str) -> bool {
    rest.strip_prefix(ASIDE).is_some_and(numbered) || is_locked_suffix(rest)
}

fn resolved(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        let parent = path.parent().and_then(|dir| dir.canonicalize().ok());
        match (parent, path.file_name()) {
            (Some(parent), Some(name)) => parent.join(name),
            _ => path.to_path_buf(),
        }
    })
}

fn folded(path: &Path) -> String {
    let text = resolved(path).to_string_lossy().into_owned();
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text
    }
}

pub(crate) fn owns(path: &Path, target: &Path) -> bool {
    let (path, target) = (folded(path), folded(target));
    target
        .strip_prefix(&path)
        .is_some_and(|rest| rest.is_empty() || rest == STAGING || is_aside_suffix(rest))
}

fn asides(path: &Path, with_locked: bool) -> Vec<PathBuf> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|found| found.strip_prefix(name))
                .is_some_and(|rest| {
                    is_aside_suffix(rest) && (with_locked || !is_locked_suffix(rest))
                })
        })
        .map(|entry| entry.path())
        .collect()
}

pub(crate) fn file_label(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn reserve_with(path: &Path, suffix: &str) -> PathBuf {
    let mut target = beside(path, suffix);
    let mut copy = 0u32;
    while target.exists() {
        copy += 1;
        target = beside(path, &format!("{suffix}.{copy}"));
    }
    target
}

pub(crate) fn reserve_aside(path: &Path) -> PathBuf {
    reserve_with(path, ASIDE)
}

fn stamp_now(path: &Path) {
    let stamped = std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
    if let Err(error) = stamped {
        log(&format!("copy not dated: {error}"));
    }
}

pub(crate) fn set_aside(path: &Path) -> Result<PathBuf, String> {
    set_aside_with(path, ASIDE)
}

fn set_aside_with(path: &Path, suffix: &str) -> Result<PathBuf, String> {
    let target = reserve_with(path, suffix);
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    write_private(&target, &bytes).map_err(|error| error.to_string())?;
    remove_if_present(path)?;
    Ok(target)
}

pub(crate) fn remove_asides(path: &Path, with_locked: bool) {
    for aside in asides(path, with_locked) {
        if let Err(error) = remove_if_present(&aside) {
            log(&format!("old copy not removed: {error}"));
        }
    }
}

pub(crate) fn expire_asides(path: &Path, kept: Duration) {
    let now = SystemTime::now();
    for aside in asides(path, false) {
        let Ok(modified) = std::fs::metadata(&aside).and_then(|meta| meta.modified()) else {
            continue;
        };
        match now.duration_since(modified) {
            Ok(age) if age > kept => {
                if let Err(error) = remove_if_present(&aside) {
                    log(&format!("expired copy not removed: {error}"));
                }
            }
            Err(ahead) if ahead.duration() > FUTURE_SLACK => stamp_now(&aside),
            _ => {}
        }
    }
}

pub fn expire_copies(path: &Path) {
    expire_asides(path, ASIDE_KEPT);
}

pub(crate) fn remove_live(path: &Path) -> Result<(), String> {
    remove_if_present(path).and(remove_if_present(&beside(path, STAGING)))
}

pub fn erase_owned(path: &Path) -> Result<(), String> {
    let mut result = remove_live(path);
    for file in asides(path, true) {
        result = result.and(remove_if_present(&file));
    }
    result
}

pub(crate) fn save_sealed(path: &Path, vault: &dyn Vault, text: &str) -> Result<(), String> {
    let sealed = vault.seal(text.as_bytes())?;
    write_private(path, &sealed).map_err(|error| error.to_string())
}

pub(crate) fn open_sealed<T>(
    path: &Path,
    vault: &dyn Vault,
    parse: impl FnOnce(&str) -> Result<T, String>,
) -> Result<Option<T>, String> {
    expire_asides(path, ASIDE_KEPT);
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let (reason, suffix) = match vault.open(&bytes) {
        Err(VaultError::Unavailable(message)) => return Err(message),
        Err(VaultError::Damaged(_)) => ("could not be decrypted", LOCKED),
        Ok(plain) => match std::str::from_utf8(&plain) {
            Err(_) => ("is not text", ASIDE),
            Ok(text) => match parse(text) {
                Ok(parsed) => return Ok(Some(parsed)),
                Err(_) => ("is damaged or from another version", ASIDE),
            },
        },
    };
    let kept = set_aside_with(path, suffix)?;
    log(&format!(
        "{} {reason}; kept as {}",
        file_label(path),
        file_label(&kept)
    ));
    if let Ok(mut set) = SET_ASIDE.lock() {
        set.push(SetAside {
            file: file_label(path),
            kept: file_label(&kept),
            locked: suffix == LOCKED,
        });
    }
    Ok(None)
}

fn publish(temporary: &Path, path: &Path) -> io::Result<()> {
    std::fs::rename(temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(temporary);
    })
}

fn stage(file: io::Result<std::fs::File>, bytes: &[u8], temporary: &Path) -> io::Result<()> {
    file.and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    })
    .inspect_err(|_| {
        let _ = std::fs::remove_file(temporary);
    })
}

pub fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    exclusive(|| write_atomically_held(path, text))
}

pub(crate) fn write_atomically_held(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = beside(path, STAGING);
    stage(
        std::fs::File::create(&temporary),
        text.as_bytes(),
        &temporary,
    )?;
    publish(&temporary, path)
}

#[cfg(unix)]
fn private_directory(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn private_directory(directory: &Path) -> io::Result<()> {
    std::fs::create_dir_all(directory)
}

#[cfg(unix)]
fn private_file(path: &Path) -> io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> io::Result<std::fs::File> {
    std::fs::File::create(path)
}

pub(crate) fn remove_if_present(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    exclusive(|| {
        if let Some(parent) = path.parent() {
            private_directory(parent)?;
        }
        let temporary = beside(path, STAGING);
        stage(private_file(&temporary), bytes, &temporary)?;
        publish(&temporary, path)
    })
}
