use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};
use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::config::Config;
use crate::log::log;
use crate::style::{Vault, VaultError};

static WRITES: Mutex<()> = Mutex::new(());

pub(crate) fn exclusive<T>(work: impl FnOnce() -> T) -> T {
    let _held = WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    work()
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

fn describe(value: &Value) -> String {
    value.clone().decorated("", "").to_string()
}

fn same(a: &Value, b: &Value) -> bool {
    match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => a == b,
        _ => describe(a) == describe(b),
    }
}

fn merge_array(stored: &mut Array, wanted: &Array) {
    let merged: Vec<(Value, bool)> = wanted
        .iter()
        .map(|value| match stored.iter().find(|kept| same(kept, value)) {
            Some(kept) => (kept.clone(), true),
            None => (value.clone(), false),
        })
        .collect();
    stored.clear();
    for (value, kept) in merged {
        if kept {
            stored.push_formatted(value);
        } else {
            stored.push(value);
        }
    }
}

fn write(table: &mut Table, key: &str, wanted: &Item) {
    if let (Some(Item::Value(stored)), Item::Value(value)) = (table.get_mut(key), wanted) {
        if let (Value::Array(stored), Value::Array(value)) = (&mut *stored, value) {
            merge_array(stored, value);
            return;
        }
        let decor = stored.decor().clone();
        *stored = value.clone();
        *stored.decor_mut() = decor;
        return;
    }
    table.insert(key, wanted.clone());
}

fn serialized(config: &Config) -> Result<DocumentMut, String> {
    toml_edit::ser::to_document(config).map_err(|error| error.to_string())
}

pub fn patch(source: &str, before: &Config, after: &Config) -> Result<String, String> {
    let mut document: DocumentMut = source.parse().map_err(|error| format!("{error}"))?;
    let (old, new) = (serialized(before)?, serialized(after)?);
    for (key, item) in new.iter() {
        let unchanged = matches!(
            (old.get(key), item),
            (Some(Item::Value(a)), Item::Value(b)) if same(a, b)
        );
        if !unchanged {
            write(document.as_table_mut(), key, item);
        }
    }
    for (key, _) in old.iter().filter(|(key, _)| new.get(key).is_none()) {
        document.remove(key);
    }
    Ok(document.to_string())
}

const UTF16_LITTLE_BOM: [u8; 2] = [0xff, 0xfe];
const UTF16_BIG_BOM: [u8; 2] = [0xfe, 0xff];

fn utf16_text(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    char::decode_utf16(bytes.as_chunks::<2>().0.iter().map(|pair| unit(*pair)))
        .map(|decoded| decoded.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn decoded(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&UTF16_LITTLE_BOM) {
        return utf16_text(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&UTF16_BIG_BOM) {
        return utf16_text(rest, u16::from_be_bytes);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(decoded(&bytes))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut named = path.as_os_str().to_owned();
    named.push(suffix);
    PathBuf::from(named)
}

const ASIDE: &str = ".bad";
const STAGING: &str = ".tmp";
pub(crate) const ASIDE_KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub(crate) const FUTURE_SLACK: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn aside_path(path: &Path) -> PathBuf {
    beside(path, ASIDE)
}

fn is_aside_suffix(rest: &str) -> bool {
    rest.strip_prefix(ASIDE).is_some_and(|numbered| {
        numbered.is_empty()
            || numbered
                .strip_prefix('.')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
    })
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

fn asides(path: &Path) -> Vec<PathBuf> {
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
                .is_some_and(is_aside_suffix)
        })
        .map(|entry| entry.path())
        .collect()
}

pub(crate) fn file_label(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

pub(crate) fn reserve_aside(path: &Path) -> PathBuf {
    let mut target = aside_path(path);
    let mut copy = 0u32;
    while target.exists() {
        copy += 1;
        target = beside(path, &format!("{ASIDE}.{copy}"));
    }
    target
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
    let target = reserve_aside(path);
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    write_private(&target, &bytes).map_err(|error| error.to_string())?;
    remove_if_present(path)?;
    Ok(target)
}

pub(crate) fn remove_asides(path: &Path) {
    for aside in asides(path) {
        if let Err(error) = remove_if_present(&aside) {
            log(&format!("old copy not removed: {error}"));
        }
    }
}

pub(crate) fn expire_asides(path: &Path, kept: Duration) {
    let now = SystemTime::now();
    for aside in asides(path) {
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
    for file in asides(path) {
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
    let reason = match vault.open(&bytes) {
        Err(VaultError::Unavailable(message)) => return Err(message),
        Err(VaultError::Damaged(_)) => "could not be decrypted",
        Ok(plain) => match std::str::from_utf8(&plain) {
            Err(_) => "is not text",
            Ok(text) => match parse(text) {
                Ok(parsed) => return Ok(Some(parsed)),
                Err(_) => "is damaged or from another version",
            },
        },
    };
    let kept = set_aside(path)?;
    log(&format!(
        "{} {reason}; kept as {}",
        file_label(path),
        file_label(&kept)
    ));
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
