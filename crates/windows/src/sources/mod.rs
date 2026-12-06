mod calendar;
mod dispatch;
mod outlook;
mod thunderbird;

use std::time::{SystemTime, UNIX_EPOCH};

use pith_core::{Offset, SourceEntry, SourceKind, local_offset};

use crate::system::clock::local_time;

pub use dispatch::com_selftest;
pub use outlook::outlook_restrict_text;

pub struct Pull {
    pub entries: Vec<SourceEntry>,
    pub etag: Option<String>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

pub fn offset() -> Offset {
    let local = local_time();
    local_offset(
        now(),
        [
            i64::from(local.wYear),
            i64::from(local.wMonth),
            i64::from(local.wDay),
            i64::from(local.wHour),
            i64::from(local.wMinute),
            i64::from(local.wSecond),
        ],
    )
}

pub fn pull(kind: SourceKind, link: &str, etag: Option<&str>) -> Result<Option<Pull>, String> {
    let (now, offset) = (now(), offset());
    match kind {
        SourceKind::Calendar => calendar::read(link, etag, now, offset),
        SourceKind::Outlook => outlook::read(now, offset).map(|entries| {
            Some(Pull {
                entries,
                etag: None,
            })
        }),
        SourceKind::Thunderbird => thunderbird::read(now, offset).map(|entries| {
            Some(Pull {
                entries,
                etag: None,
            })
        }),
    }
}
