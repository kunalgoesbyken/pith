use std::path::Path;

use pith_core::{Config, Model, ModelPreset, Transfer, available_cores};

use crate::Failure;
use crate::models::{download, find_local, preset};
use crate::worker::{Backend, cpu_supported};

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
        Failure::once(format!("this CPU lacks {missing}, which the built-in model needs; set remote_url in settings to use a server instead"))
    })?;
    let spec = preset(config.preset(recommended));
    let model_path = match config
        .model_path
        .clone()
        .or_else(|| find_local(models, spec))
    {
        Some(path) => path,
        None => download(spec, models, superseded, &|transfer| {
            on_stage(Stage::Downloading(transfer))
        })?,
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
        context_tokens: config.context_tokens,
        idle_unload_secs: config.idle_unload_secs,
    })
}
