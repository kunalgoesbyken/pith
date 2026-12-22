use std::path::{Path, PathBuf};
use std::process::Command;

use directories::BaseDirs;
use serde_json::Value;

const METADATA: &str = include_str!("metadata.json");
const SCRIPT: &str = include_str!("extension.js");
const METADATA_FILE: &str = "metadata.json";
const SCRIPT_FILE: &str = "extension.js";
const SCHEMA: &str = "org.gnome.shell";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";
const SWITCH: &str = "disable-user-extensions";

pub fn uuid() -> Option<String> {
    let metadata: Value = serde_json::from_str(METADATA).ok()?;
    metadata.get("uuid")?.as_str().map(str::to_owned)
}

pub fn version() -> Option<u32> {
    let metadata: Value = serde_json::from_str(METADATA).ok()?;
    u32::try_from(metadata.get("version")?.as_u64()?).ok()
}

fn directory(uuid: &str) -> Option<PathBuf> {
    Some(
        BaseDirs::new()?
            .data_dir()
            .join("gnome-shell")
            .join("extensions")
            .join(uuid),
    )
}

pub fn placed() -> bool {
    uuid()
        .and_then(|uuid| directory(&uuid))
        .is_some_and(|directory| directory.join(METADATA_FILE).is_file())
}

fn gnome(args: &[&str]) -> Result<String, String> {
    let output = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|error| format!("gsettings: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "gsettings {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn parse(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut characters = text.chars();
    while let Some(open) = characters.next() {
        if open != '\'' && open != '"' {
            continue;
        }
        let mut item = String::new();
        while let Some(character) = characters.next() {
            match character {
                '\\' => item.extend(characters.next()),
                closing if closing == open => break,
                other => item.push(other),
            }
        }
        items.push(item);
    }
    items
}

fn format(items: &[String]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\\', r"\\").replace('\'', r"\'")))
        .collect();
    format!("[{}]", quoted.join(", "))
}

fn list(key: &str) -> Result<Vec<String>, String> {
    gnome(&["get", SCHEMA, key]).map(|text| parse(&text))
}

fn store(key: &str, items: &[String]) -> Result<(), String> {
    gnome(&["set", SCHEMA, key, &format(items)]).map(|_| ())
}

fn enable(uuid: &str) -> Result<bool, String> {
    let mut changed = false;
    let mut disabled = list(DISABLED)?;
    if disabled.iter().any(|item| item == uuid) {
        disabled.retain(|item| item != uuid);
        store(DISABLED, &disabled)?;
        changed = true;
    }
    let mut enabled = list(ENABLED)?;
    if !enabled.iter().any(|item| item == uuid) {
        enabled.push(uuid.to_owned());
        store(ENABLED, &enabled)?;
        changed = true;
    }
    Ok(changed)
}

fn place(directory: &Path) -> Result<bool, String> {
    let mut changed = false;
    for (name, content) in [(METADATA_FILE, METADATA), (SCRIPT_FILE, SCRIPT)] {
        let path = directory.join(name);
        if std::fs::read_to_string(&path).is_ok_and(|held| held == content) {
            continue;
        }
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        std::fs::write(&path, content).map_err(|error| format!("{}: {error}", path.display()))?;
        changed = true;
    }
    Ok(changed)
}

fn home() -> Result<(String, PathBuf), String> {
    let uuid = uuid().ok_or("the bundled extension has no name")?;
    let directory = directory(&uuid).ok_or("there is no home directory to put it in")?;
    Ok((uuid, directory))
}

pub fn refresh() -> Result<bool, String> {
    let (_, directory) = home()?;
    place(&directory)
}

pub fn run() -> Result<String, String> {
    let (uuid, directory) = home()?;
    if gnome(&["get", SCHEMA, SWITCH])? == "true" {
        return Err("extensions are switched off in GNOME (disable-user-extensions). Turn them on in the Extensions app and run this again".to_string());
    }
    let placed = place(&directory)?;
    let enabled = enable(&uuid)?;
    let changes = match (placed, enabled) {
        (false, false) => "it was already installed and switched on",
        (true, false) => "files copied, it was already switched on",
        (false, true) => "files were already there, switched it on",
        (true, true) => "files copied and switched on",
    };
    Ok(format!(
        "Pith's GNOME Shell extension is in {} ({changes}; it lets Pith draw above windows and take Tab while a suggestion shows). Log out and back in once, then start Pith.",
        directory.display()
    ))
}
