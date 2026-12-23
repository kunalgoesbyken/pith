use crate::{
    Access, AppsMode, ForegroundApp, Model, Pause, RESUME_LABEL, RETRY_LABEL, Setting, SkipReason,
    Status, TrayCommand, TriggerMode,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remedy {
    Command(TrayCommand),
    Change(Setting),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub label: String,
    pub remedy: Remedy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    pub reason: String,
    pub fix: Option<Fix>,
}

const UNNAMED_APP: &str = "the app you were using";

pub struct Quiet<'a> {
    pub status: &'a Status,
    pub app: &'a ForegroundApp,
    pub raw_app: &'a str,
    pub apps_mode: AppsMode,
    pub trigger: TriggerMode,
}

impl Quiet<'_> {
    fn name(&self) -> &str {
        if self.app.name.is_empty() {
            UNNAMED_APP
        } else {
            &self.app.name
        }
    }
}

impl Why {
    fn said(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            fix: None,
        }
    }

    fn fixed_by(self, label: impl Into<String>, remedy: Remedy) -> Self {
        Self {
            fix: Some(Fix {
                label: label.into(),
                remedy,
            }),
            ..self
        }
    }

    pub fn of(quiet: &Quiet) -> Self {
        let status = quiet.status;
        if let Some(pause) = &status.pause {
            let said = match pause {
                Pause::Until(clock) => Self::said(format!("Pith is paused until {clock}.")),
                Pause::UntilResumed => Self::said("Pith is paused until you resume."),
                Pause::BatterySaver => {
                    return Self::said("Pith is paused while battery saver is on.");
                }
            };
            return said.fixed_by(RESUME_LABEL, Remedy::Command(TrayCommand::Resume));
        }
        if !status.enabled {
            return match &status.notice {
                Some(notice) => Self::said(format!("{}.", notice.summary())),
                None => Self::said("Pith is turned off.")
                    .fixed_by("Turn Pith on", Remedy::Change(Setting::Enabled(true))),
            };
        }
        match &status.model {
            Model::Failed(_) => {
                return Self::said("The model could not start.")
                    .fixed_by(RETRY_LABEL, Remedy::Command(TrayCommand::Retry));
            }
            Model::Downloading(_) => return Self::said("Pith is still downloading its model."),
            Model::Loading => return Self::said("Pith is still loading its model."),
            Model::Ready => {}
        }
        status
            .skip
            .and_then(|reason| Self::skipped(reason, quiet))
            .unwrap_or_else(|| Self::unexplained(quiet))
    }

    fn unexplained(quiet: &Quiet) -> Self {
        match quiet.trigger {
            TriggerMode::Manual => Self::said("Pith is set to suggest only when you ask.")
                .fixed_by(
                    "Suggest as I type",
                    Remedy::Change(Setting::TriggerMode(TriggerMode::Auto)),
                ),
            TriggerMode::Auto => Self::said(format!(
                "Pith has not found a reason to stay quiet in {}.",
                quiet.name()
            )),
        }
    }

    fn skipped(reason: SkipReason, quiet: &Quiet) -> Option<Self> {
        let name = quiet.name();
        Some(match reason {
            SkipReason::Disabled => Self::said("Pith is turned off."),
            SkipReason::Password => Self::said("This is a password box. Pith never reads these."),
            SkipReason::Composing => Self::said("An input method is still open in this box."),
            SkipReason::BlockedApp => return Self::blocked(quiet),
            SkipReason::Selection => Self::said("Some text is selected."),
            SkipReason::OtherSuggestion => Self::said("Another tool is already suggesting here."),
            SkipReason::TextAfterCaret => Self::said(
                "There is text after the cursor. Pith suggests there only while you type at that spot, or when you press the Suggest now key.",
            ),
            SkipReason::InsideWord => {
                Self::said("The cursor is inside a word. Pith waits for a gap between words.")
            }
            SkipReason::TooShort => {
                Self::said("There is not enough text yet. Type a few more words.")
            }
            SkipReason::NotProse => Self::said("This line is mostly symbols or numbers."),
            SkipReason::NoRoom => Self::said("There is no room for the suggestion here."),
            SkipReason::NothingGood => {
                Self::said("Pith asked the model and nothing it offered was good enough to show.")
            }
            SkipReason::Elevated => Self::said(format!(
                "Pith cannot read {name}: it runs with more rights than Pith, so Windows keeps its text from Pith."
            )),
            SkipReason::AutoPaused => Self::said(format!(
                "Pith paused itself in {name} because you ignored its suggestions."
            ))
            .fixed_by(
                format!("Resume in {name}"),
                Remedy::Command(TrayCommand::ResumeApp(quiet.raw_app.to_string())),
            ),
            SkipReason::Unreadable => {
                Self::said("Pith cannot read this text box: the app does not give Pith its text.")
            }
            SkipReason::KeysTaken => {
                Self::said("This box needs Tab and no other accept key is set.")
            }
            SkipReason::NoSpot => Self::said(format!(
                "Pith cannot tell where the text cursor is in {name}."
            )),
            SkipReason::Failed => {
                Self::said("The model gave an error when Pith asked it. pith.log has the details.")
            }
        })
    }

    fn blocked(quiet: &Quiet) -> Option<Self> {
        if quiet.raw_app.is_empty() {
            return None;
        }
        let name = quiet.name();
        let ForegroundApp {
            access,
            switch,
            paused_until,
            ..
        } = quiet.app;
        let (said, fix) = match (paused_until, access, switch) {
            (Some(until), _, _) => (
                format!("You turned Pith off in {name} until {until}."),
                Some(("Turn on in", TrayCommand::PauseApp)),
            ),
            (None, Access::On | Access::OptedIn, _) => return None,
            (None, Access::Off, Some(_)) => (
                format!("You turned Pith off in {name}."),
                Some(("Turn on in", TrayCommand::ChangeApp)),
            ),
            (None, Access::Off, None) => (format!("Pith never runs in {name}."), None),
            (None, Access::OffByDefault, _) => (
                match quiet.apps_mode {
                    AppsMode::Only => {
                        format!("Pith is only on in the apps you picked, and {name} is not one.")
                    }
                    AppsMode::AllExcept => {
                        format!("Pith starts off in {name}, because it is a code editor.")
                    }
                },
                Some(("Allow Pith in", TrayCommand::ChangeApp)),
            ),
        };
        let why = Self::said(said);
        Some(match fix {
            Some((label, command)) => {
                why.fixed_by(format!("{label} {name}"), Remedy::Command(command))
            }
            None => why,
        })
    }
}
