mod capture;
mod export;
mod forget;
mod import;
mod index;
mod item;
mod store;
#[cfg(test)]
mod tests;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::civil::SECONDS_PER_DAY;

pub(crate) use capture::{Writer, seen};
pub use export::export_json;
pub use forget::Forgetting;
pub use import::{Imported, import_json, read_export};
pub use index::{Embed, Memory};
pub use item::{Item, Kind, Note, age_text, matches_query};
pub use store::MemoryStore;

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub const RETENTION_DAYS: u64 = 30;
pub const RETENTION: Duration = Duration::from_secs(RETENTION_DAYS * SECONDS_PER_DAY);
pub const MAX_ITEMS: usize = 2000;
pub const MAX_BYTES: usize = 512 * 1024;
pub const SAVED_PER_WINDOW: usize = 5;
pub const NOTES_PER_LOOK: usize = 3;
