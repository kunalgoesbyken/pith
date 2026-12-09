use std::path::Path;

use pith_core::{CompletionRequest, Config, TrayView};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub view: TrayView,
    pub auto_paused: Vec<String>,
}

pub trait TrayPanel {
    fn show(&self, shown: Shown);
}

pub trait Host {
    fn notify(&self, text: String);
    fn open_config(&self, path: &Path, config: &Config);
    fn local_clock(&self) -> Option<(u32, u32)>;
    fn inserts_by_paste(&self, app: &str) -> bool;
}

pub trait Inference {
    fn submit(&self, generation: u64, request: CompletionRequest);
    fn cancel(&self);
    fn warm(&self, request: CompletionRequest);
    fn reload(&self, config: Config);
}

impl Inference for pith_infer::Worker {
    fn submit(&self, generation: u64, request: CompletionRequest) {
        Self::submit(self, generation, request);
    }

    fn cancel(&self) {
        Self::cancel(self);
    }

    fn warm(&self, request: CompletionRequest) {
        Self::warm(self, request);
    }

    fn reload(&self, config: Config) {
        Self::reload(self, config);
    }
}
