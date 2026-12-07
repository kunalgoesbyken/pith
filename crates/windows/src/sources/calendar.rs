use std::fs::File;
use std::io::Read;
use std::path::Path;

use pith_core::{Link, MAX_ICS_BYTES, Zone, parse_link, read_calendar};
use pith_infer::Feed;

use super::{Gateway, Pull};

const MAX_FILES: usize = 200;
const NO_LINK: &str = "Choose a calendar file or paste a private calendar link.";
const NOT_FOUND: &str = "Pith could not find that calendar file.";
const UNREADABLE: &str = "Pith could not read that calendar file.";
const TOO_LARGE: &str = "The calendar is larger than 16 MB, so Pith did not read it.";

fn read_file(path: &Path, budget: &mut usize) -> Result<String, String> {
    let file = File::open(path).map_err(|_| NOT_FOUND.to_string())?;
    let mut bytes = Vec::new();
    file.take(*budget as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREADABLE.to_string())?;
    if bytes.len() > *budget {
        return Err(TOO_LARGE.to_string());
    }
    *budget -= bytes.len();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_calendar_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ics"))
}

fn read_path(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|_| NOT_FOUND.to_string())?;
    let mut budget = MAX_ICS_BYTES;
    if !meta.is_dir() {
        return read_file(path, &mut budget);
    }
    let mut files: Vec<_> = std::fs::read_dir(path)
        .map_err(|_| UNREADABLE.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.is_file() && is_calendar_file(file))
        .collect();
    files.sort();
    files.truncate(MAX_FILES);
    let mut text = String::new();
    for file in files {
        text.push_str(&read_file(&file, &mut budget)?);
        text.push('\n');
    }
    Ok(text)
}

pub fn read(
    gateway: &dyn Gateway,
    link: &str,
    etag: Option<&str>,
    (now, zone): (i64, Zone<'_>),
) -> Result<Option<Pull>, String> {
    match parse_link(link)?.ok_or_else(|| NO_LINK.to_string())? {
        Link::Web(url) => match gateway.feed(&url, etag)? {
            Feed::Unchanged => Ok(None),
            Feed::Fresh { text, etag } => Ok(Some(Pull {
                entries: read_calendar(&text, now, zone)?,
                etag,
            })),
        },
        Link::Path(path) => {
            let text = read_path(Path::new(&path))?;
            Ok(Some(Pull {
                entries: read_calendar(&text, now, zone)?,
                etag: None,
            }))
        }
    }
}
