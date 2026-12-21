use std::path::Path;

use pith_core::Config;
use pith_shell::{Host, local_clock};

use super::{notify, open_config};
use crate::apps::APPS;

pub struct LinuxHost;

impl Host for LinuxHost {
    fn notify(&self, text: String) {
        notify(text);
    }

    fn open_config(&self, path: &Path, config: &Config) {
        open_config(path, config);
    }

    fn local_clock(&self) -> Option<(u32, u32)> {
        local_clock()
    }

    fn inserts_by_paste(&self, app: &str) -> bool {
        APPS.inserts_by_paste(app)
    }
}
