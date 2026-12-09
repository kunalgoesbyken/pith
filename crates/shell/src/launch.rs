use std::io::{self, ErrorKind};
use std::path::PathBuf;

const LABEL_KEY: &str = "Label";

#[derive(Clone)]
pub struct LaunchAgent {
    path: PathBuf,
    label: String,
    program: Vec<String>,
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn agent_plist(label: &str, program: &[String]) -> String {
    let arguments: String = program
        .iter()
        .map(|argument| format!("    <string>{}</string>\n", escaped(argument)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>{LABEL_KEY}</key>\n  <string>{}</string>\n  <key>ProgramArguments</key>\n  <array>\n{arguments}  </array>\n  <key>RunAtLoad</key>\n  <true/>\n  <key>ProcessType</key>\n  <string>Interactive</string>\n</dict>\n</plist>\n",
        escaped(label)
    )
}

impl LaunchAgent {
    pub fn new(directory: PathBuf, label: &str, program: Vec<String>) -> Self {
        Self {
            path: directory.join(format!("{label}.plist")),
            label: label.to_string(),
            program,
        }
    }

    pub fn enabled(&self) -> bool {
        self.path.exists()
    }

    pub fn set(&self, enabled: bool) -> io::Result<()> {
        if !enabled {
            return match std::fs::remove_file(&self.path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        if let Some(directory) = self.path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        std::fs::write(&self.path, agent_plist(&self.label, &self.program))
    }

    pub fn refresh(&self) -> io::Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        let wanted = agent_plist(&self.label, &self.program);
        if std::fs::read_to_string(&self.path).is_ok_and(|current| current == wanted) {
            return Ok(());
        }
        std::fs::write(&self.path, wanted)
    }
}
