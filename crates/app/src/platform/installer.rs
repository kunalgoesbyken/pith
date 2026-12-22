use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use directories::ProjectDirs;
use pith_core::log;
use pith_infer::{
    REPOSITORY, Release, UpdateCheck, UpdateFailure, Updater, avx_build_would_run, release_url,
};
use pith_windows::{BACKGROUND_FLAG, erase_data_folder, forget_start_with_windows_under};
use url::Url;
use velopack::locator::{LocationContext, auto_locate_app_manifest};
use velopack::sources::GithubSource;
use velopack::{
    Error, UpdateCheck as Found, UpdateInfo, UpdateManager, UpdateOptions, VelopackApp,
};

const AVX_CHANNEL: &str = "win-avx";

static RESTARTED: AtomicBool = AtomicBool::new(false);

pub struct Installed(UpdateManager);

pub fn run_hooks() {
    VelopackApp::build()
        .set_auto_apply_on_startup(false)
        .on_restarted(|_| RESTARTED.store(true, Ordering::Relaxed))
        .on_before_uninstall_fast_callback(|_| {
            if let Ok(locator) = auto_locate_app_manifest(LocationContext::FromCurrentExe) {
                let _ = forget_start_with_windows_under(&locator.get_root_dir());
                if let Some(dirs) = ProjectDirs::from("", "", "Pith") {
                    erase_data_folder(dirs.data_local_dir());
                }
            }
        })
        .run();
}

pub fn replaced_on_update(exe: &Path) -> bool {
    auto_locate_app_manifest(LocationContext::FromSpecifiedAppExecutable(
        exe.to_path_buf(),
    ))
    .is_ok()
}

fn restart_args(args: impl Iterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = args.skip(1).collect();
    if !kept.iter().any(|arg| arg == BACKGROUND_FLAG) {
        kept.push(BACKGROUND_FLAG.to_string());
    }
    kept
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
        url: release_url(&format!("v{version}")),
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

pub fn switch_to_avx_build() {
    if !avx_build_would_run() {
        return;
    }
    std::thread::spawn(|| {
        let Some(source) = source(REPOSITORY) else {
            return;
        };
        let options = UpdateOptions {
            ExplicitChannel: Some(AVX_CHANNEL.to_string()),
            AllowVersionDowngrade: true,
            ..Default::default()
        };
        let Ok(manager) = UpdateManager::new(source, Some(options), None) else {
            return;
        };
        log("this CPU lacks AVX2, switching to the build for it");
        let update = match manager.check_for_updates() {
            Ok(Found::UpdateAvailable(update)) => update,
            Ok(_) => return log("no build for this CPU was found"),
            Err(error) => return log(&format!("build for this CPU not found: {error}")),
        };
        if let Err(error) = manager.download_updates(&update, None) {
            return log(&format!("build for this CPU not downloaded: {error}"));
        }
        if let Err(error) =
            manager.apply_updates_and_restart_with_args(&*update, restart_args(std::env::args()))
        {
            log(&format!("build for this CPU not applied: {error}"));
        }
    });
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
            .wait_exit_then_apply_updates(&pending, true, true, restart_args(std::env::args()))
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_keeps_the_flags_and_starts_in_the_tray_once() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(
            restart_args(args(&["pith.exe"]).into_iter()),
            args(&[BACKGROUND_FLAG])
        );
        assert_eq!(
            restart_args(args(&["pith.exe", "--threads", "2"]).into_iter()),
            args(&["--threads", "2", BACKGROUND_FLAG])
        );
        assert_eq!(
            restart_args(args(&["pith.exe", BACKGROUND_FLAG, "--model", "a b.gguf"]).into_iter()),
            args(&[BACKGROUND_FLAG, "--model", "a b.gguf"])
        );
    }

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

    #[test]
    fn only_a_program_folder_the_updater_replaces_counts_as_replaced() {
        let root = std::env::temp_dir().join(format!("pith-velopack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let current = root.join("current");
        std::fs::create_dir_all(&current).unwrap();
        let exe = current.join("pith.exe");
        assert!(!replaced_on_update(&exe));
        std::fs::write(root.join("Update.exe"), "").unwrap();
        assert!(!replaced_on_update(&exe));
        std::fs::write(
            current.join("sq.version"),
            "<package><metadata><id>pith</id><version>0.3.4</version><mainExe>pith.exe</mainExe></metadata></package>",
        )
        .unwrap();
        assert!(replaced_on_update(&exe));
        assert!(!replaced_on_update(
            &root.join("elsewhere").join("pith.exe")
        ));
        let _ = std::fs::remove_dir_all(&root);
    }
}
