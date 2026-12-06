use std::path::Path;

use pith_core::Transfer;

use crate::Failure;
use crate::models::{ModelSpec, download_files, files_bytes, files_ready};

pub const SPEECH_FOLDER: &str = "speech-model";
pub const SPEECH_MODEL_FILE: &str = "model-tiny-en-q80.gguf";
pub const SPEECH_CONFIG_FILE: &str = "config-tiny-en.json";
pub const SPEECH_TOKENIZER_FILE: &str = "tokenizer-tiny-en.json";

const fn file(
    name: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
) -> ModelSpec {
    ModelSpec {
        file: name,
        url,
        bytes,
        sha256,
    }
}

pub const SPEECH_FILES: [ModelSpec; 3] = [
    file(
        SPEECH_MODEL_FILE,
        "https://huggingface.co/lmz/candle-whisper/resolve/02d8350e5402f18725eadb6101b4963d181b0b5e/model-tiny-en-q80.gguf",
        41_841_216,
        "07997efe0b8d3577fc45d9b307ef578a01346f4088a5da4bd92377aaa3f72986",
    ),
    file(
        SPEECH_CONFIG_FILE,
        "https://huggingface.co/lmz/candle-whisper/resolve/02d8350e5402f18725eadb6101b4963d181b0b5e/config-tiny-en.json",
        1_937,
        "b5366317df280f79e6cc366f259f379674f81a8721d458acf2e00680ccb10b1d",
    ),
    file(
        SPEECH_TOKENIZER_FILE,
        "https://huggingface.co/lmz/candle-whisper/resolve/02d8350e5402f18725eadb6101b4963d181b0b5e/tokenizer-tiny-en.json",
        2_405_679,
        "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    ),
];

pub fn speech_ready(dir: &Path) -> bool {
    files_ready(dir, &SPEECH_FILES)
}

pub fn speech_bytes() -> u64 {
    files_bytes(&SPEECH_FILES)
}

pub fn download_speech(
    dir: &Path,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(Transfer),
) -> Result<(), Failure> {
    download_files(&SPEECH_FILES, dir, cancelled, progress)
}
