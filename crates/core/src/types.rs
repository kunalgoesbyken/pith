use crate::context::nearby::Nearby;
use crate::render::placement::Placement;
use crate::style::Recipient;
use crate::text::suffix::{After, Suffix};
use crate::{CompletionRequest, Rgb};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    pub family: Option<String>,
    pub px: Option<f32>,
    pub color: Option<Rgb>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldSnapshot {
    pub field_id: u64,
    pub app: String,
    pub window_title: String,
    pub window_key: String,
    pub full_title: String,
    pub before: String,
    pub after: After,
    pub has_selection: bool,
    pub is_password: bool,
    pub composing: bool,
    pub private_window: bool,
    pub language: Option<String>,
    pub placement: Option<Placement>,
    pub style: TextStyle,
    pub after_color: Option<Rgb>,
    pub nearby: Nearby,
    pub chat_with: Option<Recipient>,
    pub bounds: Option<Rect>,
    pub tab_moves_on: bool,
    pub single_line: bool,
    pub caret_moves: u32,
    pub typed_here: bool,
    pub arriving: usize,
}

impl FieldSnapshot {
    pub fn mid_line(&self) -> bool {
        matches!(self.after.suffix(), Suffix::Text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Shown(usize),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Newline,
    Sentence,
    WordLimit,
    MaxTokens,
    EndOfText,
    LowConfidence,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub text: String,
    pub mean_logprob: Option<f32>,
    pub first_word_logprob: Option<f32>,
    pub tokens: usize,
    pub prompt_tokens_evaluated: usize,
    pub stop: StopReason,
}

impl StopReason {
    pub fn is_cut(self) -> bool {
        matches!(self, Self::MaxTokens | Self::LowConfidence)
    }
}

impl Completion {
    pub fn cancelled(prompt_tokens_evaluated: usize) -> Self {
        Self {
            text: String::new(),
            mean_logprob: None,
            first_word_logprob: None,
            tokens: 0,
            prompt_tokens_evaluated,
            stop: StopReason::Cancelled,
        }
    }

    pub fn logprob_label(&self) -> String {
        match self.mean_logprob {
            Some(mean) => format!("{mean:.2}"),
            None => "unknown".to_string(),
        }
    }
}

pub fn average_logprob(sum: f32, scored: usize) -> Option<f32> {
    (scored > 0).then(|| sum / scored as f32)
}

pub trait Completer {
    fn complete(
        &mut self,
        request: &CompletionRequest,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Completion, String>;

    fn warm(&mut self, _request: &CompletionRequest, _cancelled: &dyn Fn() -> bool) {}
}
