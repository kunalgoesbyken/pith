mod lines;
mod profile;
mod signoff;
mod store;
#[cfg(test)]
mod tests;

pub use lines::{MAX_LINE_CHARS, MAX_LINES, Tidied};
pub use profile::{Profile, SOURCE};
pub(crate) use signoff::Notice;
pub use signoff::{NOTICE_AFTER, SignOff};
pub use store::ProfileStore;
