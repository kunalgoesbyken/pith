use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use pith_core::{MAX_MBOX_BYTES, SourceEntry, SourceKind, Zone, read_mbox};

const MAX_FILES: usize = 12;
const PER_FILE: usize = 40;
const TOTAL: usize = 80;
const MAX_INI_BYTES: u64 = 256 * 1024;
const FOLDERS: [&str; 5] = ["inbox", "sent", "sent items", "sent mail", "sent messages"];
const NOT_FOUND: &str = "Thunderbird was not found on this PC.";

#[derive(Default)]
struct Section {
    name: String,
    path: String,
    relative: bool,
    chosen: bool,
}

fn sections(text: &str) -> Vec<Section> {
    let mut found: Vec<Section> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            found.push(Section {
                name: name.to_string(),
                relative: true,
                ..Section::default()
            });
        } else if let (Some(section), Some((key, value))) = (found.last_mut(), line.split_once('='))
        {
            match key.trim().to_ascii_lowercase().as_str() {
                "default" if section.name.starts_with("Install") => {
                    section.path = value.trim().to_string();
                }
                "path" => section.path = value.trim().to_string(),
                "isrelative" => section.relative = value.trim() != "0",
                "default" => section.chosen = value.trim() == "1",
                _ => {}
            }
        }
    }
    found
}

fn profile_dir(root: &Path) -> Option<PathBuf> {
    let source = std::fs::File::open(root.join("profiles.ini")).ok()?;
    let mut text = String::new();
    source.take(MAX_INI_BYTES).read_to_string(&mut text).ok()?;
    let found = sections(&text);
    let install = found
        .iter()
        .find(|section| section.name.starts_with("Install") && !section.path.is_empty());
    let profile = found
        .iter()
        .filter(|section| section.name.starts_with("Profile") && !section.path.is_empty())
        .find(|section| section.chosen)
        .or_else(|| {
            found
                .iter()
                .find(|section| section.name.starts_with("Profile") && !section.path.is_empty())
        });
    let (path, relative) = match (install, profile) {
        (Some(install), _) => (install.path.as_str(), true),
        (None, Some(profile)) => (profile.path.as_str(), profile.relative),
        (None, None) => return None,
    };
    let dir = if relative {
        root.join(path)
    } else {
        PathBuf::from(path)
    };
    dir.is_dir().then_some(dir)
}

fn mail_files(profile: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for top in ["Mail", "ImapMail"] {
        let Ok(accounts) = std::fs::read_dir(profile.join(top)) else {
            continue;
        };
        for account in accounts.flatten().filter(|entry| entry.path().is_dir()) {
            let Ok(entries) = std::fs::read_dir(account.path()) else {
                continue;
            };
            files.extend(entries.flatten().map(|entry| entry.path()).filter(|path| {
                path.is_file()
                    && path.extension().is_none()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| FOLDERS.contains(&name.to_lowercase().as_str()))
            }));
        }
    }
    files.sort_by_cached_key(|path| {
        std::cmp::Reverse(
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok(),
        )
    });
    files.truncate(MAX_FILES);
    files
}

fn tail(path: &Path) -> Option<(Vec<u8>, bool)> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let partial = length > MAX_MBOX_BYTES as u64;
    if partial {
        file.seek(SeekFrom::Start(length - MAX_MBOX_BYTES as u64))
            .ok()?;
    }
    let mut bytes = Vec::with_capacity(MAX_MBOX_BYTES.min(length as usize));
    file.take(MAX_MBOX_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some((bytes, partial))
}

pub fn read(now: i64, zone: Zone<'_>) -> Result<Vec<SourceEntry>, String> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| NOT_FOUND.to_string())?;
    let root = Path::new(&appdata).join("Thunderbird");
    let profile = profile_dir(&root).ok_or_else(|| NOT_FOUND.to_string())?;
    let mut entries: Vec<SourceEntry> = mail_files(&profile)
        .iter()
        .filter_map(|file| tail(file))
        .flat_map(|(bytes, partial)| {
            read_mbox(
                SourceKind::Thunderbird,
                &bytes,
                partial,
                now,
                (zone, PER_FILE),
            )
        })
        .collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    entries.truncate(TOTAL);
    Ok(entries)
}
