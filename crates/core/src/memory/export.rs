use serde::Serialize;

use super::item::{Item, Kind};
use crate::civil::iso_utc;

#[derive(Serialize)]
struct Exported<'a> {
    kind: Kind,
    text: &'a str,
    app: &'a str,
    title: &'a str,
    time: String,
}

pub fn export_json(items: &[Item]) -> Result<String, String> {
    let records: Vec<Exported> = items
        .iter()
        .map(|item| Exported {
            kind: item.kind,
            text: &item.text,
            app: &item.app,
            title: &item.title,
            time: iso_utc(item.at),
        })
        .collect();
    serde_json::to_string_pretty(&records).map_err(|error| error.to_string())
}
