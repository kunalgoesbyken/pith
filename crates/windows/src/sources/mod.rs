mod calendar;
mod dispatch;
mod outlook;
#[cfg(feature = "testing")]
mod selftest;
mod thunderbird;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pith_core::{MAX_ICS_BYTES, SourceEntry, SourceKind, Zone};
use pith_infer::{Feed, fetch_feed};

use crate::host::clock::utc_offset_at;

#[cfg(feature = "testing")]
pub use outlook::outlook_restrict_text;
#[cfg(feature = "testing")]
pub use selftest::com_selftest;

const READ_DEADLINE: Duration = Duration::from_secs(90);
const HUNG_FOR: Duration = Duration::from_secs(10 * 60);

pub struct Pull {
    pub entries: Vec<SourceEntry>,
    pub etag: Option<String>,
}

pub trait Gateway: Send + Sync {
    fn feed(&self, url: &str, etag: Option<&str>) -> Result<Feed, String>;
    fn outlook(&self, now: i64, zone: Zone<'_>) -> Result<Vec<SourceEntry>, String>;
    fn deadline(&self) -> Duration {
        READ_DEADLINE
    }

    fn hung_after(&self) -> Duration {
        HUNG_FOR
    }

    fn now(&self) -> i64 {
        now()
    }
}

pub struct Live;

impl Gateway for Live {
    fn feed(&self, url: &str, etag: Option<&str>) -> Result<Feed, String> {
        fetch_feed(url, MAX_ICS_BYTES, etag)
    }

    fn outlook(&self, now: i64, zone: Zone<'_>) -> Result<Vec<SourceEntry>, String> {
        outlook::read(now, zone)
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

pub fn zone() -> Zone<'static> {
    Zone::new(&utc_offset_at)
}

pub fn pull(
    gateway: &dyn Gateway,
    kind: SourceKind,
    link: &str,
    etag: Option<&str>,
) -> Result<Option<Pull>, String> {
    let (now, zone) = (gateway.now(), zone());
    match kind {
        SourceKind::Calendar => calendar::read(gateway, link, etag, (now, zone)),
        SourceKind::Outlook => gateway.outlook(now, zone).map(|entries| {
            Some(Pull {
                entries,
                etag: None,
            })
        }),
        SourceKind::Thunderbird => thunderbird::read(now, zone).map(|entries| {
            Some(Pull {
                entries,
                etag: None,
            })
        }),
    }
}
