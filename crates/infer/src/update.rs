use std::time::Duration;

use pith_core::CheckResult;
use semver::Version;
use serde::Deserialize;

pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const _: () = assert!(
    !REPOSITORY.is_empty(),
    "set repository.workspace = true in crates/infer/Cargo.toml"
);
const RELEASES_PER_PAGE: u32 = 30;
const TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = concat!("pith/", env!("CARGO_PKG_VERSION"));
const ACCEPT: &str = "application/vnd.github+json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateFailure {
    Offline,
    RateLimited,
    BadResponse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheck {
    UpToDate,
    Available(Release),
    Staged(Release),
    Failed(UpdateFailure),
}

#[derive(Deserialize)]
struct Entry {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl UpdateCheck {
    pub fn outcome(&self) -> CheckResult<'_> {
        match self {
            Self::UpToDate => CheckResult::UpToDate,
            Self::Available(release) | Self::Staged(release) => {
                CheckResult::Available(&release.version)
            }
            Self::Failed(_) => CheckResult::Failed,
        }
    }
}

pub trait Updater: Send + Sync {
    fn check(&self, install: bool) -> UpdateCheck;
    fn restart(&self) -> Result<(), String>;
}

pub fn release_url(tag: &str) -> String {
    format!("{REPOSITORY}/releases/tag/{tag}")
}

fn running() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

fn releases_url() -> String {
    let api = REPOSITORY.replacen("https://github.com/", "https://api.github.com/repos/", 1);
    format!("{api}/releases?per_page={RELEASES_PER_PAGE}")
}

fn failure(error: ureq::Error) -> UpdateFailure {
    match error {
        ureq::Error::StatusCode(403 | 429) => UpdateFailure::RateLimited,
        ureq::Error::StatusCode(_) | ureq::Error::Json(_) | ureq::Error::BodyExceedsLimit(_) => {
            UpdateFailure::BadResponse
        }
        _ => UpdateFailure::Offline,
    }
}

fn releases() -> Result<Vec<Entry>, UpdateFailure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .tls_config(crate::trust::tls())
        .user_agent(USER_AGENT)
        .build()
        .into();
    match agent.get(releases_url()).header("Accept", ACCEPT).call() {
        Ok(mut response) => response.body_mut().read_json().map_err(failure),
        Err(error) => Err(failure(error)),
    }
}

fn stable(entry: Entry) -> Option<(Version, String)> {
    if entry.draft || entry.prerelease {
        return None;
    }
    let digits = entry
        .tag_name
        .strip_prefix(['v', 'V'])
        .unwrap_or(&entry.tag_name);
    let version = Version::parse(digits).ok()?;
    version.pre.is_empty().then_some((version, entry.tag_name))
}

fn newest_above(running: &Version, entries: Vec<Entry>) -> Option<Release> {
    entries
        .into_iter()
        .filter_map(stable)
        .filter(|(version, _)| version > running)
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(version, tag)| Release {
            version: version.to_string(),
            url: release_url(&tag),
        })
}

pub fn check_for_update() -> UpdateCheck {
    match releases() {
        Ok(entries) => {
            newest_above(&running(), entries).map_or(UpdateCheck::UpToDate, UpdateCheck::Available)
        }
        Err(failure) => UpdateCheck::Failed(failure),
    }
}
