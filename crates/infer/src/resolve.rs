use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use pith_core::{Config, Model, ModelPreset, ModelSpec, Transfer, available_cores};

use crate::Failure;
use crate::models::{download, find_local, is_intact, remove_model};
use crate::worker::{Backend, avx_build_would_run, cpu_supported};

static LOAD_FAILURE: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

#[cfg(feature = "llama")]
pub(crate) fn note_load_failure(path: &Path, error: &str) {
    *LOAD_FAILURE.lock().unwrap_or_else(PoisonError::into_inner) =
        Some((path.to_path_buf(), error.to_string()));
}

fn take_load_failure(path: &Path) -> Option<String> {
    LOAD_FAILURE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take_if(|(failed, _)| failed == path)
        .map(|(_, error)| error)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Downloading(Transfer),
    Loading { file: String },
}

impl From<&Stage> for Model {
    fn from(stage: &Stage) -> Self {
        match stage {
            Stage::Downloading(transfer) => Self::Downloading(*transfer),
            Stage::Loading { .. } => Self::Loading,
        }
    }
}

fn catalog_file(
    spec: &ModelSpec,
    models: &Path,
    superseded: &dyn Fn() -> bool,
    on_stage: &dyn Fn(Stage),
) -> Result<PathBuf, Failure> {
    if let Some(path) = find_local(models, spec) {
        let Some(error) = take_load_failure(&path) else {
            return Ok(path);
        };
        if is_intact(&path, spec, superseded)? {
            return Err(Failure::once(error));
        }
        remove_model(models, spec).map_err(|error| Failure::from(error.to_string()))?;
    }
    download(spec, models, superseded, &|transfer| {
        on_stage(Stage::Downloading(transfer))
    })
}

pub fn resolve_backend(
    config: &Config,
    recommended: ModelPreset,
    models: &Path,
    superseded: &dyn Fn() -> bool,
    on_stage: &dyn Fn(Stage),
) -> Result<Backend, Failure> {
    if let Some(url) = config.remote_url.clone() {
        return Ok(Backend::Remote {
            url,
            model: config.remote_model.clone(),
        });
    }
    cpu_supported().map_err(|missing| {
        let instead = if cfg!(windows) && avx_build_would_run() {
            "Pith installed with pith-setup.exe fetches a build for this CPU and restarts by itself while update checks are on, or set remote_url in settings to use a server"
        } else {
            "set remote_url in settings to use a server instead"
        };
        Failure::once(format!("this CPU lacks {missing}, which the built-in model needs; {instead}"))
    })?;
    let spec = config.preset(recommended).spec();
    let model_path = match config.model_path.clone() {
        Some(path) => path,
        None => catalog_file(spec, models, superseded, on_stage)?,
    };
    on_stage(Stage::Loading {
        file: model_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    });
    Ok(Backend::Local {
        model_path,
        threads: config.resolved_threads(available_cores()),
        runtime: config.inference_runtime,
        context_tokens: config.context_tokens,
        idle_unload_secs: config.idle_unload_secs,
    })
}
