use std::io;
use std::path::Path;

use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::config::Config;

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
