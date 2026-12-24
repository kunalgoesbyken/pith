use std::fmt;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

const RESULTS_FILE: &str = "results.md";
const RESULTS_HEADER: &str = "| App | Field | Variant | Reads text before caret | Caret | Ghost suggestion | Ghost follows a window move | Accept inserts | Undo | Memory | Empty box | Nearby text | Result |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";
const NONE: &str = "-";

#[derive(Clone, Copy)]
pub enum App {
    Chrome,
    Edge,
    Electron,
    ElectronLegacy,
    Notepad,
}

fn plain_cases() -> Vec<Case> {
    [Field::Textarea, Field::Editable, Field::Quill]
        .into_iter()
        .map(|field| Case {
            field,
            variant: Variant::Default,
        })
        .collect()
}

fn layout_cases() -> Vec<Case> {
    plain_cases()
        .into_iter()
        .chain([
            Case {
                field: Field::Editable,
                variant: Variant::Email,
            },
            Case {
                field: Field::Textarea,
                variant: Variant::Chat,
            },
            Case {
                field: Field::Quill,
                variant: Variant::Bare,
            },
            Case {
                field: Field::Textarea,
                variant: Variant::Narrow,
            },
            Case {
                field: Field::Editable,
                variant: Variant::Narrow,
            },
            Case {
                field: Field::Textarea,
                variant: Variant::SlowRead,
            },
            Case {
                field: Field::Editable,
                variant: Variant::SlowRead,
            },
            Case {
                field: Field::Textarea,
                variant: Variant::LostRead,
            },
            Case {
                field: Field::Input,
                variant: Variant::Default,
            },
            Case {
                field: Field::Textarea,
                variant: Variant::Midline,
            },
        ])
        .collect()
}

impl App {
    pub fn from_arg(name: &str) -> Option<Self> {
        match name {
            "chrome" => Some(App::Chrome),
            "edge" => Some(App::Edge),
            "electron" => Some(App::Electron),
            "electron-legacy" => Some(App::ElectronLegacy),
            "notepad" => Some(App::Notepad),
            _ => None,
        }
    }

    pub fn optional(self) -> bool {
        matches!(self, App::Electron | App::Notepad)
    }

    pub fn cases(self) -> Vec<Case> {
        match self {
            App::Notepad => vec![Case {
                field: Field::Native,
                variant: Variant::Default,
            }],
            App::ElectronLegacy => vec![Case {
                field: Field::Textarea,
                variant: Variant::Default,
            }],
            App::Electron => layout_cases(),
            App::Chrome | App::Edge => layout_cases()
                .into_iter()
                .chain(
                    [Variant::GhostText, Variant::GhostMark].map(|variant| Case {
                        field: Field::Editable,
                        variant,
                    }),
                )
                .collect(),
        }
    }
}

impl fmt::Display for App {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            App::Chrome => "chrome",
            App::Edge => "edge",
            App::Electron => "electron",
            App::ElectronLegacy => "electron-legacy",
            App::Notepad => "notepad",
        })
    }
}

#[derive(Clone, Copy)]
pub enum Field {
    Textarea,
    Editable,
    Quill,
    Native,
    Input,
}

impl fmt::Display for Field {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Field::Textarea => "textarea",
            Field::Editable => "editable",
            Field::Quill => "quill",
            Field::Native => "native",
            Field::Input => "input",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Default,
    Email,
    Chat,
    Compose,
    Narrow,
    GhostText,
    GhostMark,
    Bare,
    SlowRead,
    LostRead,
    Midline,
}

impl Variant {
    pub fn layout(self) -> Option<&'static str> {
        match self {
            Variant::Email | Variant::Compose => Some("email"),
            Variant::Chat => Some("chat"),
            Variant::Narrow => Some("narrow"),
            Variant::Default
            | Variant::GhostText
            | Variant::GhostMark
            | Variant::Bare
            | Variant::SlowRead
            | Variant::LostRead
            | Variant::Midline => None,
        }
    }

    pub fn bare(self) -> bool {
        self == Variant::Bare
    }

    pub fn look(self) -> Option<&'static str> {
        (self == Variant::Compose).then_some("compose")
    }

    pub fn ghost(self) -> Option<&'static str> {
        match self {
            Variant::GhostText => Some("text"),
            Variant::GhostMark => Some("mark"),
            Variant::Default
            | Variant::Email
            | Variant::Chat
            | Variant::Compose
            | Variant::Narrow
            | Variant::Bare
            | Variant::SlowRead
            | Variant::LostRead
            | Variant::Midline => None,
        }
    }
}

impl fmt::Display for Variant {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Variant::Default => "default",
            Variant::Email => "email",
            Variant::Chat => "chat",
            Variant::Compose => "compose",
            Variant::Narrow => "narrow",
            Variant::GhostText => "ghost-text",
            Variant::GhostMark => "ghost-mark",
            Variant::Bare => "bare",
            Variant::SlowRead => "slow-read",
            Variant::LostRead => "lost-read",
            Variant::Midline => "midline",
        })
    }
}

#[derive(Clone, Copy)]
pub struct Case {
    pub field: Field,
    pub variant: Variant,
}

pub enum Outcome {
    Pass,
    Fail(String),
    Skipped(&'static str),
}

impl fmt::Display for Outcome {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Pass => out.write_str("pass"),
            Outcome::Fail(reason) => write!(out, "FAIL: {reason}"),
            Outcome::Skipped(reason) => write!(out, "skipped: {reason}"),
        }
    }
}

pub struct Row {
    app: App,
    case: Case,
    pub reads: String,
    pub caret: String,
    pub ghost: String,
    pub follow: String,
    pub accept: String,
    pub undo: String,
    pub memory: String,
    pub empty: String,
    pub nearby: String,
    outcome: Outcome,
}

impl Row {
    pub fn new(app: App, case: Case) -> Self {
        Self {
            app,
            case,
            reads: NONE.to_string(),
            caret: NONE.to_string(),
            ghost: NONE.to_string(),
            follow: NONE.to_string(),
            accept: NONE.to_string(),
            undo: NONE.to_string(),
            memory: NONE.to_string(),
            empty: NONE.to_string(),
            nearby: NONE.to_string(),
            outcome: Outcome::Pass,
        }
    }

    pub fn skipped(app: App, case: Case, reason: &'static str) -> Self {
        Self {
            outcome: Outcome::Skipped(reason),
            ..Self::new(app, case)
        }
    }

    pub fn fail(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        match &mut self.outcome {
            Outcome::Pass => self.outcome = Outcome::Fail(reason),
            Outcome::Fail(existing) => {
                existing.push_str("; ");
                existing.push_str(&reason);
            }
            Outcome::Skipped(_) => {}
        }
    }

    pub fn failed(&self) -> bool {
        matches!(self.outcome, Outcome::Fail(_))
    }

    fn markdown(&self) -> String {
        let cells = [
            self.app.to_string(),
            self.case.field.to_string(),
            self.case.variant.to_string(),
            self.reads.clone(),
            self.caret.clone(),
            self.ghost.clone(),
            self.follow.clone(),
            self.accept.clone(),
            self.undo.clone(),
            self.memory.clone(),
            self.empty.clone(),
            self.nearby.clone(),
            self.outcome.to_string(),
        ];
        let cells: Vec<String> = cells
            .iter()
            .map(|cell| cell.replace(['|', '\n'], " "))
            .collect();
        format!("| {} |\n", cells.join(" | "))
    }
}

pub fn record(out: &Path, row: &Row) {
    let line = row.markdown();
    print!("{line}");
    let path = out.join(RESULTS_FILE);
    let fresh = !path.exists();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        if fresh {
            let _ = file.write_all(RESULTS_HEADER.as_bytes());
        }
        let _ = file.write_all(line.as_bytes());
    }
}
