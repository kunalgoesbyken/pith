use crate::{Pause, SkipReason, Transfer};

pub const MODEL_READY_NOTICE: &str = "The model is downloaded and checked. Pith is ready.";
pub const DOWNLOADING_TITLE: &str = "Downloading the model";

const RUNNING_NOTICE: &str = "Pith is running in the tray";
const PREPARING_NOTICE: &str =
    "Pith is still getting its model ready. Open Settings, Model to see the progress or retry.";
const FAILED_NOTICE: &str =
    "Pith could not get its model ready. Open Settings, Model, then choose Retry.";

pub fn model_failed_notice(error: &str) -> String {
    format!("Pith could not load its model: {error}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Model {
    Loading,
    Downloading(Transfer),
    Ready,
    Failed(String),
}

impl Model {
    pub fn welcome_closed_notice(&self) -> &'static str {
        match self {
            Self::Ready => RUNNING_NOTICE,
            Self::Failed(_) => FAILED_NOTICE,
            Self::Loading | Self::Downloading(_) => PREPARING_NOTICE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Ignored(String),
    NotSaved(String),
}

impl Notice {
    pub fn line(&self) -> String {
        match self {
            Self::Ignored(detail) => format!("Settings ignored: {detail}"),
            Self::NotSaved(detail) => format!("Settings not saved: {detail}"),
        }
    }

    pub fn summary(&self) -> &'static str {
        match self {
            Self::Ignored(_) => "Settings ignored: config.toml has an error",
            Self::NotSaved(_) => "Settings not saved: config.toml could not be written",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub model: Model,
    pub pause: Option<Pause>,
    pub enabled: bool,
    pub skip: Option<SkipReason>,
    pub notice: Option<Notice>,
}

pub fn skip_label(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Disabled => "turned off",
        SkipReason::Password => "password field",
        SkipReason::Composing => "composing text",
        SkipReason::BlockedApp => "turned off in this app",
        SkipReason::Selection => "text is selected",
        SkipReason::OtherSuggestion => "another tool is suggesting",
        SkipReason::TextAfterCaret => "text after the cursor, not typing here",
        SkipReason::InsideWord => "cursor is inside a word",
        SkipReason::TooShort => "not enough text yet",
        SkipReason::NotProse => "not prose",
        SkipReason::NoRoom => "no room for the suggestion",
        SkipReason::NothingGood => "nothing good to suggest this time",
        SkipReason::Elevated => "app runs as administrator",
        SkipReason::AutoPaused => "paused here after ignored suggestions",
        SkipReason::Unreadable => "cannot read this text box",
        SkipReason::KeysTaken => "this box needs Tab and no other accept key is set",
        SkipReason::NoSpot => "cannot find the text cursor",
        SkipReason::Failed => "the model gave an error",
    }
}

impl Status {
    pub fn line(&self) -> String {
        self.describe(true)
    }

    pub fn summary(&self) -> String {
        self.describe(false)
    }

    fn describe(&self, detail: bool) -> String {
        match (&self.pause, &self.model) {
            (Some(Pause::Until(clock)), _) => format!("Paused until {clock}"),
            (Some(Pause::UntilResumed), _) => "Paused until you resume".to_string(),
            (Some(Pause::BatterySaver), _) => "Paused while battery saver is on".to_string(),
            (None, _) if !self.enabled => match &self.notice {
                Some(notice) if detail => notice.line(),
                Some(notice) => notice.summary().to_string(),
                None => "Turned off".to_string(),
            },
            (None, Model::Failed(error)) if detail => format!("Error: {error}"),
            (None, Model::Failed(_)) => "Error: the model could not start".to_string(),
            (None, Model::Downloading(transfer)) => {
                format!("{DOWNLOADING_TITLE}: {}", transfer.describe())
            }
            (None, Model::Loading) => "Loading model".to_string(),
            (None, Model::Ready) => match (&self.notice, self.skip) {
                (Some(notice), _) if detail => notice.line(),
                (Some(notice), _) => notice.summary().to_string(),
                (None, Some(reason)) => format!("Skipped: {}", skip_label(reason)),
                (None, None) => "Ready".to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(
        model: Model,
        pause: Option<Pause>,
        enabled: bool,
        skip: Option<SkipReason>,
    ) -> Status {
        Status {
            model,
            pause,
            enabled,
            skip,
            notice: None,
        }
    }

    #[test]
    fn line_follows_the_documented_priority() {
        let skip = Some(SkipReason::Password);
        let rows = [
            (status(Model::Ready, None, true, None), "Ready"),
            (
                Status {
                    notice: Some(Notice::Ignored("max_words must be at least 1".into())),
                    ..status(Model::Ready, None, true, skip)
                },
                "Settings ignored: max_words must be at least 1",
            ),
            (
                status(Model::Ready, None, true, skip),
                "Skipped: password field",
            ),
            (status(Model::Loading, None, true, skip), "Loading model"),
            (
                status(
                    Model::Downloading(Transfer {
                        done: 120_000_000,
                        total: 271_000_000,
                        bytes_per_second: Some(3_800_000),
                    }),
                    None,
                    true,
                    None,
                ),
                "Downloading the model: 120 of 271 MB, about 40 s left",
            ),
            (
                status(Model::Failed("no CPU".into()), None, true, skip),
                "Error: no CPU",
            ),
            (status(Model::Ready, None, false, skip), "Turned off"),
            (
                status(
                    Model::Loading,
                    Some(Pause::Until("14:35".into())),
                    true,
                    skip,
                ),
                "Paused until 14:35",
            ),
            (
                status(Model::Ready, Some(Pause::UntilResumed), false, None),
                "Paused until you resume",
            ),
            (
                status(Model::Ready, Some(Pause::BatterySaver), true, skip),
                "Paused while battery saver is on",
            ),
        ];
        for (status, expected) in rows {
            assert_eq!(status.line(), expected, "{status:?}");
        }
    }
}
