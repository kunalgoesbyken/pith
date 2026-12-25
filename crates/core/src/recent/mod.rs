mod fuse;
mod glimpse;
mod hits;
mod lexicon;
mod rank;
mod recall;
mod store;
#[cfg(test)]
mod tests;
mod words;

use std::time::Duration;

use crate::civil::SECONDS_PER_MINUTE;

pub use glimpse::{Glimpse, admits as may_recall, may_ask, may_look};
pub(crate) use glimpse::{
    is_guarded, is_sensitive, looks_confidential, looks_secret, may_keep, snippets,
};
pub use hits::Hit;
pub(crate) use rank::search;
pub use recall::{Attribution, Recall, Recalled, Remembered};
pub use store::Recent;
pub(crate) use store::Window;
pub use words::is_private_title;

pub const WINDOW: Duration = Duration::from_secs(45 * SECONDS_PER_MINUTE);
pub const RECALL_TOKENS: usize = 96;
pub const RAW_CHARS: usize = 8000;
