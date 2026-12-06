use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use crate::{Backend, Config, ModelPreset, hide_paths, hide_remote, log_tail};

const LOG_LINES: usize = 50;
const MAX_LINE_CHARS: usize = 200;
const HIDDEN: &str = "(hidden)";
const MASKED: char = '\u{2026}';
const QUOTES: [char; 3] = ['"', '\'', '`'];
const ESCAPE: char = '\\';

pub struct Diagnostics<'a> {
    pub os: &'a str,
    pub status: &'a str,
    pub config: &'a Config,
    pub recommended: ModelPreset,
    pub log: Option<&'a Path>,
    pub private: &'a [PathBuf],
}

fn mask_quoted(text: &str) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut open = None;
    let mut escaped = false;
    for character in text.chars() {
        match open {
            Some(_) if escaped => escaped = false,
            Some(_) if character == ESCAPE => escaped = true,
            Some(quote) if character == quote => {
                masked.push(character);
                open = None;
            }
            Some(_) => {}
            None => {
                masked.push(character);
                if QUOTES.contains(&character) {
                    masked.push(MASKED);
                    open = Some(character);
                }
            }
        }
    }
    masked
}

fn clipped(line: &str) -> String {
    let mut shown: String = line.chars().take(MAX_LINE_CHARS).collect();
    if line.chars().count() > MAX_LINE_CHARS {
        shown.push(MASKED);
    }
    shown
}

impl Diagnostics<'_> {
    fn hide(&self, text: &str) -> String {
        let text = hide_paths(text, self.private);
        match self.config.remote_url.as_deref() {
            Some(url) => hide_remote(&text, url),
            None => text,
        }
    }

    fn model(&self) -> String {
        match self.config.backend(self.recommended) {
            Backend::Remote { model, .. } => format!(
                "remote server (address hidden), model {}",
                model.unwrap_or("default")
            ),
            Backend::File(path) => format!(
                "custom file {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            Backend::Preset(preset) => format!("{} model", preset.label()),
        }
    }

    fn settings(&self) -> String {
        let Ok(mut document) = self.config.to_toml().parse::<DocumentMut>() else {
            return String::new();
        };
        if document.contains_key("remote_url") {
            document["remote_url"] = value(HIDDEN);
        }
        if let Some(name) = self.config.model_path.as_deref().and_then(Path::file_name) {
            document["model_path"] = value(name.to_string_lossy().into_owned());
        }
        if let Some(name) = self.config.models_dir.as_deref().and_then(Path::file_name) {
            document["models_dir"] = value(name.to_string_lossy().into_owned());
        }
        self.hide(&document.to_string())
    }

    fn log_lines(&self) -> Vec<String> {
        let lines = self
            .log
            .map(|path| log_tail(path, LOG_LINES))
            .unwrap_or_default();
        lines
            .iter()
            .map(|line| line.chars().filter(|c| !c.is_control()).collect::<String>())
            .map(|line| clipped(&mask_quoted(&self.hide(&line))))
            .collect()
    }

    pub fn report(&self) -> String {
        let lines = self.log_lines();
        let log = if lines.is_empty() {
            "(empty)".to_string()
        } else {
            lines.join("\n")
        };
        format!(
            "Pith {}\nSystem: {}\nModel: {}\nStatus: {}\n\nNo text you typed is included.\n\nSettings:\n{}\nLast {} log lines:\n{}\n",
            env!("CARGO_PKG_VERSION"),
            self.hide(self.os),
            self.hide(&self.model()),
            self.hide(&mask_quoted(self.status)),
            self.settings(),
            LOG_LINES,
            log
        )
    }
}
