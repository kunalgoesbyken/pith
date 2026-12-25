mod dictation;
mod embed;
mod failure;
mod feed;
#[cfg(feature = "llama")]
mod llama;
mod models;
mod remote;
mod resolve;
mod sampling;
#[cfg(feature = "llama")]
mod slots;
mod space;
mod trust;
mod update;
mod worker;

pub use dictation::{
    MAX_SPEECH_SECONDS, SPEECH_FILES, SPEECH_FOLDER, SPEECH_RATE, Transcriber, Transcript,
    download_speech, read_wav, speech_bytes, speech_ready, spoken,
};
pub use embed::{EMBEDDER_FOLDER, StaticEmbedder, download_embedder, embedder_bytes};
pub use failure::Failure;
pub use feed::{Feed, fetch_feed};
#[cfg(feature = "llama")]
pub use llama::{LlamaModelHandle, LlamaSession};
pub use models::{
    Folders, ModelSpec, download, download_with_idle_limit, downloaded, find_local, models_dir,
    partial_path, partly_downloaded, remove_model,
};
pub use resolve::{Stage, resolve_backend};
pub use update::{
    REPOSITORY, Release, UpdateCheck, UpdateFailure, Updater, check_for_update, release_url,
};
pub use worker::{
    Backend, DoneCallback, Phase, Prepare, Ready, ReadyCallback, Worker, avx_build_would_run,
};

pub const GPU_ENABLED: bool = cfg!(any(feature = "vulkan", feature = "metal"));
