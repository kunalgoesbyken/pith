use std::path::Path;

use pith_core::{Embed, Transfer};
use safetensors::{Dtype, SafeTensors};
use serde::Deserialize;
use tokenizers::Tokenizer;
use tokenizers::models::ModelWrapper;

use crate::Failure;
use crate::models::{ModelSpec, download_files, files_bytes, model_file};

pub const EMBEDDER_FOLDER: &str = "meaning-model";

const CONFIG_FILE: &str = "config.json";
const TOKENIZER_FILE: &str = "tokenizer.json";
const WEIGHTS_FILE: &str = "model.safetensors";
const TABLE: &str = "embeddings";
const DEFAULT_MAX_LENGTH: usize = 512;
const NORM_FLOOR: f32 = 1e-12;
const LANES: usize = 16;

const EMBEDDER_FILES: [ModelSpec; 3] = [
    model_file(
        CONFIG_FILE,
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/config.json",
        200,
        "daa72b103b89a3fe0a5620710f518b5723347301a0142eef7b0413600382fa9a",
    ),
    model_file(
        TOKENIZER_FILE,
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/tokenizer.json",
        718_504,
        "37cd76732f3877bd1863b9dbc209984ebd70f8361e4e322f8d06426848e0ced1",
    ),
    model_file(
        WEIGHTS_FILE,
        "https://huggingface.co/minishlab/blink-8M/resolve/54c84674b9493639220a4762db2ce261a61daa4d/model.safetensors",
        30_720_088,
        "e10d60e7e4b2cbaafaf3282f1eec108b597047f8013088f77178aa2ef0055866",
    ),
];

pub fn embedder_bytes() -> u64 {
    files_bytes(&EMBEDDER_FILES)
}

pub fn download_embedder(
    dir: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<(), Failure> {
    download_files(&EMBEDDER_FILES, dir, cancelled, progress)
}

#[derive(Deserialize)]
struct Settings {
    #[serde(default = "normalizes")]
    normalize: bool,
    #[serde(default = "default_max_length")]
    max_length: Option<usize>,
}

fn normalizes() -> bool {
    true
}

fn default_max_length() -> Option<usize> {
    Some(DEFAULT_MAX_LENGTH)
}

pub struct StaticEmbedder {
    tokenizer: Tokenizer,
    table: Vec<f32>,
    dim: usize,
    unknown: Option<u32>,
    median_token_bytes: usize,
    settings: Settings,
}

impl StaticEmbedder {
    pub fn load(dir: &Path) -> Result<Self, String> {
        Self::read(dir)
            .map_err(|error| format!("The meaning search model could not be loaded: {error}"))
    }

    fn read(dir: &Path) -> Result<Self, String> {
        let settings: Settings = serde_json::from_slice(&read(dir, CONFIG_FILE)?)
            .map_err(|error| format!("{CONFIG_FILE}: {error}"))?;
        let mut tokenizer = Tokenizer::from_file(dir.join(TOKENIZER_FILE))
            .map_err(|error| format!("{TOKENIZER_FILE}: {error}"))?;
        tokenizer
            .with_truncation(None)
            .map_err(|error| format!("{TOKENIZER_FILE}: {error}"))?
            .with_padding(None);
        let weights = read(dir, WEIGHTS_FILE)?;
        let tensors = SafeTensors::deserialize(&weights)
            .map_err(|error| format!("{WEIGHTS_FILE}: {error}"))?;
        let tensor = tensors
            .tensor(TABLE)
            .map_err(|error| format!("{WEIGHTS_FILE}: {error}"))?;
        let [rows, dim] = tensor.shape() else {
            return Err(format!("{WEIGHTS_FILE}: {TABLE} is not a table"));
        };
        if tensor.dtype() != Dtype::F32 || *dim == 0 {
            return Err(format!("{WEIGHTS_FILE}: {TABLE} is not f32 rows"));
        }
        let table: Vec<f32> = tensor
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&bytes| f32::from_le_bytes(bytes))
            .collect();
        let tokens = tokenizer
            .get_vocab(true)
            .values()
            .max()
            .map_or(0, |&id| id as usize + 1);
        if tokens > *rows || table.len() != rows * dim {
            return Err(format!("{WEIGHTS_FILE} does not match {TOKENIZER_FILE}"));
        }
        let unknown = match tokenizer.get_model() {
            ModelWrapper::WordPiece(model) => tokenizer.token_to_id(&model.unk_token),
            _ => None,
        };
        let mut lengths: Vec<usize> = tokenizer.get_vocab(false).keys().map(String::len).collect();
        lengths.sort_unstable();
        Ok(Self {
            tokenizer,
            table,
            dim: *dim,
            unknown,
            median_token_bytes: lengths.get(lengths.len() / 2).copied().unwrap_or(1),
            settings,
        })
    }
}

fn sum_of_squares(values: &[f32]) -> f32 {
    let mut lanes = [0.0_f32; LANES];
    let (chunks, rest) = values.as_chunks::<LANES>();
    for chunk in chunks {
        for (lane, value) in lanes.iter_mut().zip(chunk) {
            *lane += value * value;
        }
    }
    rest.iter().fold(lanes.iter().sum::<f32>(), |total, value| {
        total + value * value
    })
}

fn read(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    std::fs::read(dir.join(name)).map_err(|error| format!("{name}: {error}"))
}

impl Embed for StaticEmbedder {
    fn embed(&self, text: &str) -> Vec<f32> {
        let mut sum = vec![0.0_f32; self.dim];
        let text = self.settings.max_length.map_or(text, |max| {
            let end = text
                .char_indices()
                .nth(max.saturating_mul(self.median_token_bytes))
                .map_or(text.len(), |(index, _)| index);
            &text[..end]
        });
        let Ok(encoding) = self.tokenizer.encode_fast(text, false) else {
            return sum;
        };
        let ids = encoding.get_ids();
        let ids = &ids[..self
            .settings
            .max_length
            .map_or(ids.len(), |max| max.min(ids.len()))];
        let mut used = 0_usize;
        for &id in ids.iter().filter(|&&id| Some(id) != self.unknown) {
            let row = &self.table[id as usize * self.dim..][..self.dim];
            for (total, value) in sum.iter_mut().zip(row) {
                *total += value;
            }
            used += 1;
        }
        let count = used.max(1) as f32;
        for value in &mut sum {
            *value /= count;
        }
        if self.settings.normalize {
            let norm = sum_of_squares(&sum).sqrt().max(NORM_FLOOR);
            for value in &mut sum {
                *value /= norm;
            }
        }
        sum
    }
}
