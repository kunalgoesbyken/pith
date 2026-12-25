use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use pith_core::{
    AppCatalog, CONFIG_FILE, Completion, Config, Hardware, LOG_FILE, ModelPreset, log,
};
use pith_infer::{Failure, Folders, Phase, Ready, Stage, Worker, resolve_backend};

const MODEL_FLAG: &str = "--model";
const THREADS_FLAG: &str = "--threads";
const ONBOARDED_MARKER: &str = "onboarded";
const PORTABLE_FOLDER: &str = "data";

pub struct Roots {
    pub config: PathBuf,
    pub data: PathBuf,
    pub portable: bool,
}

fn portable_data(exe: &Path, replaced_on_update: fn(&Path) -> bool) -> Option<PathBuf> {
    Some(exe.parent()?.join(PORTABLE_FOLDER)).filter(|dir| dir.is_dir() && !replaced_on_update(exe))
}

impl Roots {
    pub fn resolve(replaced_on_update: fn(&Path) -> bool) -> Result<Self, String> {
        let exe = std::env::current_exe().ok();
        if let Some(data) = exe
            .as_deref()
            .and_then(|exe| portable_data(exe, replaced_on_update))
        {
            return Ok(Self {
                config: data.clone(),
                data,
                portable: true,
            });
        }
        let dirs = ProjectDirs::from("", "", "Pith")
            .ok_or_else(|| "no home directory was found".to_string())?;
        Ok(Self {
            config: dirs.config_dir().to_path_buf(),
            data: dirs.data_local_dir().to_path_buf(),
            portable: false,
        })
    }

    pub fn folders(&self) -> Folders {
        Folders::new(self.config.clone(), self.data.clone())
    }
}

pub struct Paths {
    pub config: PathBuf,
    pub log: PathBuf,
    pub onboarded: PathBuf,
}

impl Paths {
    pub fn of(roots: &Roots) -> Self {
        Self {
            config: roots.config.join(CONFIG_FILE),
            log: roots.data.join(LOG_FILE),
            onboarded: roots.data.join(ONBOARDED_MARKER),
        }
    }
}

pub struct Extra {
    pub name: &'static str,
    pub takes_value: bool,
}

pub struct Cli {
    pub model: Option<PathBuf>,
    pub threads: Option<usize>,
    extras: Vec<(&'static str, Option<String>)>,
}

impl Cli {
    pub fn parse(args: &[String], extras: &[&[Extra]]) -> Result<Self, String> {
        let mut cli = Self {
            model: None,
            threads: None,
            extras: Vec::new(),
        };
        let mut args = args.iter().skip(1);
        while let Some(arg) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            if arg == MODEL_FLAG {
                cli.model = Some(PathBuf::from(value(MODEL_FLAG)?));
            } else if arg == THREADS_FLAG {
                cli.threads = Some(
                    value(THREADS_FLAG)?
                        .parse()
                        .map_err(|_| format!("{THREADS_FLAG} takes a number"))?,
                );
            } else if let Some(extra) = extras
                .iter()
                .copied()
                .flatten()
                .find(|extra| extra.name == arg)
            {
                let given = if extra.takes_value {
                    Some(value(extra.name)?)
                } else {
                    None
                };
                cli.extras.push((extra.name, given));
            } else {
                return Err(format!("unknown option {arg}"));
            }
        }
        Ok(cli)
    }

    pub fn has(&self, name: &str) -> bool {
        self.extras.iter().any(|(known, _)| *known == name)
    }

    #[cfg(feature = "e2e")]
    pub fn value(&self, name: &str) -> Option<&str> {
        self.extras
            .iter()
            .find(|(known, _)| *known == name)
            .and_then(|(_, value)| value.as_deref())
    }
}

pub fn load_config(path: &Path, cli: &Cli, apps: &'static AppCatalog) -> Result<Config, String> {
    let recovered = Config::load_recovering(path, apps);
    if !recovered.is_clean() {
        log(&format!(
            "settings not fully read: {}; paused {}",
            recovered
                .unreadable
                .clone()
                .unwrap_or_else(|| recovered.keys().join(", ")),
            recovered.locked()
        ));
    }
    if let Some(model) = cli.model.as_deref().filter(|model| !model.is_file()) {
        return Err(format!("{MODEL_FLAG}: no file at {}", model.display()));
    }
    let config = recovered.config;
    let overridden = Config {
        model_path: cli.model.clone().or(config.model_path),
        threads: cli.threads.unwrap_or(config.threads),
        ..config
    };
    overridden.validate()
}

pub fn recommend(machine: Hardware) -> ModelPreset {
    let recommended = machine.recommended_model();
    log(&format!(
        "{} MiB memory, {} cores, recommended model: {}",
        machine.ram_mib,
        machine.cores,
        recommended.label()
    ));
    recommended
}

pub enum WorkerMessage {
    Preparing(Stage),
    Ready(Result<Ready, Failure>),
    Done(u64, Result<Completion, String>),
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod unix {
    use std::path::PathBuf;

    use pith_core::{AppCatalog, CONFIG_FILE, Config, Diagnostics, ModelPreset};
    use pith_shell::{Inbound, Start};

    use super::{Cli, Extra, Paths, Roots, WorkerMessage};

    pub const OPEN_SETTINGS: &str = "--settings";
    pub const DIAGNOSTICS: &str = "--diagnostics";
    pub const FLAGS: &[Extra] = &[
        Extra {
            name: OPEN_SETTINGS,
            takes_value: false,
        },
        Extra {
            name: DIAGNOSTICS,
            takes_value: false,
        },
    ];
    const HOME_VARIABLE: &str = "HOME";
    const NOT_CHECKED: &str = "not checked (run from the command line)";

    pub fn inbound(message: WorkerMessage) -> Inbound {
        match message {
            WorkerMessage::Preparing(stage) => Inbound::Preparing(stage),
            WorkerMessage::Ready(status) => Inbound::Ready(
                status
                    .map(|ready| ready.name)
                    .map_err(|failure| failure.message),
            ),
            WorkerMessage::Done(generation, result) => Inbound::Done(generation, result),
        }
    }

    pub fn start_view(cli: &Cli, paths: &Paths) -> Start {
        if cli.has(OPEN_SETTINGS) {
            Start::Home
        } else if paths.onboarded.exists() {
            Start::Tray
        } else {
            Start::Welcome(paths.onboarded.clone())
        }
    }

    pub fn diagnostics(
        apps: &'static AppCatalog,
        os: &str,
        recommended: ModelPreset,
    ) -> Result<(), String> {
        let roots = Roots::resolve(|_| false)?;
        let paths = Paths::of(&roots);
        let (config, status) = match Config::peek(&paths.config, apps) {
            Ok(config) => (config, NOT_CHECKED.to_string()),
            Err(_) => (
                Config::with_apps(apps),
                format!("{NOT_CHECKED}; {CONFIG_FILE} has an error, defaults shown"),
            ),
        };
        let private: Vec<PathBuf> = std::env::var_os(HOME_VARIABLE)
            .map(PathBuf::from)
            .into_iter()
            .chain([roots.data.clone(), paths.config.clone()])
            .collect();
        let report = Diagnostics {
            os,
            status: &status,
            why: None,
            config: &config,
            recommended,
            log: Some(&paths.log),
            private: &private,
        }
        .report();
        print!("{report}");
        Ok(())
    }
}

pub fn spawn_worker(
    config: &Config,
    recommended: ModelPreset,
    folders: Folders,
    notify: impl Fn(WorkerMessage) + Clone + Send + 'static,
) -> Worker {
    let (preparing, reloading, ready, done) =
        (notify.clone(), notify.clone(), notify.clone(), notify);
    Worker::spawn(
        config.clone(),
        Box::new(move |config, superseded| {
            let models = folders.models(config);
            resolve_backend(config, recommended, &models, superseded, &|stage| {
                preparing(WorkerMessage::Preparing(stage))
            })
        }),
        Box::new(move |status| match status {
            Ok(Ready {
                name,
                phase: Phase::Loading,
                ..
            }) => reloading(WorkerMessage::Preparing(Stage::Loading { file: name })),
            status => ready(WorkerMessage::Ready(status)),
        }),
        Box::new(move |generation, result| done(WorkerMessage::Done(generation, result))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pith-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_data_folder_next_to_the_program_makes_it_portable_and_nothing_else_does() {
        let dir = scratch("portable");
        let exe = dir.join("pith.exe");
        let kept = |_: &Path| false;
        assert_eq!(portable_data(&exe, kept), None);
        std::fs::write(dir.join("data"), "not a folder").unwrap();
        assert_eq!(portable_data(&exe, kept), None);
        std::fs::remove_file(dir.join("data")).unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        assert_eq!(portable_data(&exe, kept), Some(dir.join("data")));
        assert_eq!(portable_data(&exe, |_| true), None);
        assert_eq!(portable_data(Path::new(""), kept), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
