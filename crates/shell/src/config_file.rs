use std::io;
use std::path::Path;

use pith_core::Config;

pub fn ensure_config(path: &Path, config: &Config) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    std::fs::write(path, config.to_toml())
}
