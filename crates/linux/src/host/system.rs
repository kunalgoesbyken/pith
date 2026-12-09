use std::path::Path;

use pith_core::Config;
use pith_shell::Host;

use super::{local_clock, notify, open_config};
use crate::apps::inserts_by_paste;

pub struct System;

impl Host for System {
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
        inserts_by_paste(app)
    }
}
