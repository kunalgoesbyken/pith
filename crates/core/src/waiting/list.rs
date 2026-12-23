use super::promise::find_promise;
use super::store::WaitingStore;
use crate::Config;
use crate::files::fingerprint;
use crate::memory::{Item as Memory, Kind as MemoryKind};
use crate::sources::{Zone, day_label};

const DAY: i64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    pub what: String,
    pub who: String,
    pub when: String,
    pub day: i64,
}

fn promise_when(due: i64, today: i64) -> String {
    let label = day_label(due * DAY);
    match due - today {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        ahead if ahead > 1 => format!("by {label}"),
        _ => format!("was due {label}"),
    }
}

pub fn items(
    config: &Config,
    memory: &[Memory],
    marks: &WaitingStore,
    (now, zone): (u64, Zone<'_>),
) -> Vec<Item> {
    if !config.waiting || !config.uses_memory() {
        return Vec::new();
    }
    let today = zone.to_local(now.cast_signed()).div_euclid(DAY);
    let mut found: Vec<Item> = memory
        .iter()
        .filter(|item| item.kind == MemoryKind::Wrote && item.is_kept_by(config))
        .filter_map(|item| {
            let promise = find_promise(&item.text, zone.to_local(item.at.cast_signed()))?;
            Some(Item {
                key: fingerprint(&format!("said:{}:{}", item.key(), item.at)),
                what: promise.what,
                who: item.app.clone(),
                when: promise_when(promise.day, today),
                day: promise.day,
            })
        })
        .filter(|item| today + 1 >= item.day && !marks.is_marked(&item.key))
        .collect();
    found.sort_by(|a, b| a.day.cmp(&b.day).then_with(|| a.key.cmp(&b.key)));
    found
}
