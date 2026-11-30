use std::path::Path;

use model2vec_rs::model::StaticModel;
use pith_core::{Embed, Transfer};

use crate::Failure;
use crate::models::{ModelSpec, download, find_local};

pub const EMBEDDER_FOLDER: &str = "meaning-model";

const fn file(
    file: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
) -> ModelSpec {
    ModelSpec {
        file,
        url,
        bytes,
        sha256,
    }
}

pub const EMBEDDER_FILES: [ModelSpec; 3] = [
    file(
        "config.json",
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/config.json",
        200,
        "daa72b103b89a3fe0a5620710f518b5723347301a0142eef7b0413600382fa9a",
    ),
    file(
        "tokenizer.json",
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/tokenizer.json",
        718_504,
        "37cd76732f3877bd1863b9dbc209984ebd70f8361e4e322f8d06426848e0ced1",
    ),
    file(
        "model.safetensors",
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/model.safetensors",
        30_720_088,
        "e10d60e7e4b2cbaafaf3282f1eec108b597047f8013088f77178aa2ef0055866",
    ),
];

pub fn embedder_ready(dir: &Path) -> bool {
    EMBEDDER_FILES
        .iter()
        .all(|spec| find_local(dir, spec).is_some())
}

pub fn embedder_bytes() -> u64 {
    EMBEDDER_FILES.iter().map(|spec| spec.bytes).sum()
}

pub fn download_embedder(
    dir: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<(), Failure> {
    let total = embedder_bytes();
    let mut finished = 0;
    for spec in &EMBEDDER_FILES {
        if find_local(dir, spec).is_none() {
            download(spec, dir, cancelled, &|transfer| {
                progress(Transfer {
                    done: finished + transfer.done,
                    total,
                    bytes_per_second: transfer.bytes_per_second,
                });
            })?;
        }
        finished += spec.bytes;
    }
    Ok(())
}

pub struct StaticEmbedder(StaticModel);

impl StaticEmbedder {
    pub fn load(dir: &Path) -> Result<Self, String> {
        StaticModel::from_pretrained(dir, None, None, None)
            .map(Self)
            .map_err(|error| format!("The meaning search model could not be loaded: {error}"))
    }
}

impl Embed for StaticEmbedder {
    fn embed(&self, text: &str) -> Vec<f32> {
        self.0.encode_single(text)
    }
}
