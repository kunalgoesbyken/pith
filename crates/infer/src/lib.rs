mod embed;
mod failure;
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

pub use embed::{
    EMBEDDER_FILES, EMBEDDER_FOLDER, StaticEmbedder, download_embedder, embedder_bytes,
    embedder_ready,
};
pub use failure::Failure;
#[cfg(feature = "llama")]
pub use llama::{LlamaModelHandle, LlamaSession};
pub use models::{
    LARGE_MODEL, ModelSpec, SMALL_MODEL, STANDARD_MODEL, download, download_with_idle_limit,
    find_local, partial_path, preset,
};
pub use remote::RemoteCompleter;
pub use resolve::{Stage, resolve_backend};
pub use update::{Release, UpdateCheck, UpdateFailure, Updater, check_for_update};
pub use worker::{Backend, DoneCallback, Prepare, ReadyCallback, Worker, cpu_supported};
