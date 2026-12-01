use std::sync::atomic::{AtomicBool, Ordering};

use pith_core::log;
use pith_infer::{Release, UpdateCheck, UpdateFailure, Updater};
use pith_windows::{BACKGROUND_FLAG, set_start_with_windows};
use url::Url;
use velopack::sources::GithubSource;
use velopack::{Error, UpdateCheck as Found, UpdateInfo, UpdateManager, VelopackApp};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const _: () = assert!(
    !REPOSITORY.is_empty(),
    "set repository.workspace = true in crates/app/Cargo.toml"
);

static RESTARTED: AtomicBool = AtomicBool::new(false);

pub struct Installed(UpdateManager);

pub fn run_hooks() {
    VelopackApp::build()
        .set_auto_apply_on_startup(false)
        .on_restarted(|_| RESTARTED.store(true, Ordering::Relaxed))
        .on_before_uninstall_fast_callback(|_| {
            let _ = set_start_with_windows(false);
        })
        .run();
}

fn failed(error: &Error) -> UpdateCheck {
    log(&format!("update not staged: {error}"));
    UpdateCheck::Failed(match error {
        Error::Network(_) => UpdateFailure::Offline,
        _ => UpdateFailure::BadResponse,
    })
}

fn release_of(update: &UpdateInfo) -> Release {
    let version = update.TargetFullRelease.Version.clone();
    Release {
        url: format!("{REPOSITORY}/releases/tag/v{version}"),
        version,
    }
}

fn source(repository: &str) -> Option<GithubSource> {
    Url::parse(repository.trim_end_matches('/')).ok()?;
    Some(GithubSource::new(repository, None, false))
}

impl Installed {
    pub fn open() -> Option<Self> {
        let Some(source) = source(REPOSITORY) else {
            log(&format!("updates off, bad repository url: {REPOSITORY}"));
            return None;
        };
        UpdateManager::new(source, None, None).ok().map(Self)
    }

    pub fn apply_pending(&self, allowed: bool) {
        if !allowed || RESTARTED.load(Ordering::Relaxed) {
            return;
        }
        let Some(pending) = self.0.get_update_pending_restart() else {
            return;
        };
        log(&format!("applying update {}", pending.Version));
        if let Err(error) = self
            .0
            .apply_updates_and_restart_with_args(&pending, std::env::args().skip(1))
        {
            log(&format!("update not applied: {error}"));
        }
    }

    fn stage(&self, update: &UpdateInfo) -> UpdateCheck {
        match self.0.download_updates(update, None) {
            Ok(()) => UpdateCheck::Staged(release_of(update)),
            Err(error) => failed(&error),
        }
    }
}

impl Updater for Installed {
    fn check(&self, install: bool) -> UpdateCheck {
        match self.0.check_for_updates() {
            Ok(Found::UpdateAvailable(update)) if install => self.stage(&update),
            Ok(Found::UpdateAvailable(update)) => UpdateCheck::Available(release_of(&update)),
            Ok(_) => UpdateCheck::UpToDate,
            Err(error) => failed(&error),
        }
    }

    fn restart(&self) -> Result<(), String> {
        let pending = self
            .0
            .get_update_pending_restart()
            .ok_or("no update is waiting")?;
        self.0
            .wait_exit_then_apply_updates(&pending, true, true, [BACKGROUND_FLAG])
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_repository_is_accepted() {
        assert!(source(REPOSITORY).is_some());
    }

    #[test]
    fn a_trailing_slash_is_accepted() {
        assert!(source("https://github.com/kunalgoesbyken/pith/").is_some());
    }

    #[test]
    fn a_bad_repository_turns_updates_off_instead_of_panicking() {
        for bad in [
            "",
            "/",
            "pith",
            "github.com/kunalgoesbyken/pith",
            "https://",
        ] {
            assert!(source(bad).is_none(), "{bad:?}");
        }
    }
}
