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
mod update;
mod worker;

pub use dictation::{
    MAX_SPEECH_SECONDS, SPEECH_FILES, SPEECH_FOLDER, SPEECH_RATE, Transcriber, Transcript,
    download_speech, read_wav, speech_bytes, speech_ready, spoken,
};
pub use embed::{
    EMBEDDER_FILES, EMBEDDER_FOLDER, StaticEmbedder, download_embedder, embedder_bytes,
    embedder_ready,
};
pub use failure::Failure;
pub use feed::{Feed, fetch_feed};
#[cfg(feature = "llama")]
pub use llama::{LlamaModelHandle, LlamaSession};
pub use models::{
    Folders, ModelSpec, download, download_with_idle_limit, downloaded, find_local, models_dir,
    partial_path, partly_downloaded, remove_model,
};
pub use remote::RemoteCompleter;
pub use resolve::{Stage, resolve_backend};
pub use update::{Release, UpdateCheck, UpdateFailure, Updater, check_for_update};
pub use worker::{
    Backend, DoneCallback, Prepare, Ready, ReadyCallback, Worker, avx_build_would_run,
    cpu_supported,
};

pub const GPU_ENABLED: bool = cfg!(any(feature = "vulkan", feature = "metal"));
