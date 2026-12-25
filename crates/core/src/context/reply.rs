use super::figures::invented_figure;
use super::flaws::{Flaw, flaw, is_header_line};
use super::prompt::{CompletionRequest, Gate, build_asked, cut_to_sentences, suggestion};
use crate::recent::Recalled;
use crate::style::Primer;
use crate::{
    Completion, Config, FieldSnapshot, StopReason, sentence_end, split_partial, whole_sentences,
};

pub const REPLY_LEAD: &str = "My reply to this message:";
const REPLY_SENTENCES: usize = 3;
const REPLY_LINE_BREAKS: usize = 2;

pub fn build_reply(
    field: &FieldSnapshot,
    config: &Config,
    primer: &Primer,
    recalled: &Recalled,
) -> CompletionRequest {
    let (typed, partial) = split_partial(&field.before);
    let base = build_asked(field, config, primer, recalled);
    CompletionRequest {
        prompt: format!("{}{REPLY_LEAD}\n{typed}", base.prompt),
        forced_prefix: partial.to_string(),
        max_sentences: REPLY_SENTENCES,
        max_line_breaks: REPLY_LINE_BREAKS,
        ..base
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    CutOff,
    InventedFigure,
    Flawed(Flaw),
    Empty,
}

impl Dropped {
    pub fn name(self) -> &'static str {
        match self {
            Self::CutOff => "cut off",
            Self::InventedFigure => "invented figure",
            Self::Flawed(flaw) => flaw.name(),
            Self::Empty => "empty",
        }
    }
}

fn before_invented_figure<'a>(
    text: &'a str,
    typed: &str,
    prompt: &str,
) -> Result<&'a str, Dropped> {
    let Some(at) = invented_figure(text, typed, prompt) else {
        return Ok(text);
    };
    let kept = whole_sentences(&text[..at]);
    if sentence_end(kept).is_some() {
        Ok(kept)
    } else {
        Err(Dropped::InventedFigure)
    }
}

fn first_reply<'a>(text: &'a str, prompt: &str) -> &'a str {
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let line_text = line.trim();
        let new_block = line_text.is_empty() && sentence_end(&text[..end]).is_some();
        if new_block || line_text.starts_with(REPLY_LEAD) || is_header_line(line_text, prompt) {
            break;
        }
        end += line.len();
    }
    &text[..end]
}

pub fn checked_reply(
    completion: &Completion,
    field: &FieldSnapshot,
    config: &Config,
    prompt: &str,
) -> Result<String, Dropped> {
    let body = first_reply(&completion.text, prompt);
    if body.trim().is_empty() && !completion.text.trim().is_empty() {
        return Err(Dropped::Flawed(Flaw::HeaderLabel));
    }
    let stop = if body.len() < completion.text.len() {
        StopReason::Newline
    } else {
        completion.stop
    };
    let (text, cut) = cut_to_sentences(&Completion {
        text: body.to_string(),
        stop,
        ..completion.clone()
    });
    if cut && sentence_end(&text).is_none() {
        return Err(Dropped::CutOff);
    }
    let text = before_invented_figure(&text, &field.before, prompt)?.to_string();
    if let Some(flaw) = flaw(&text, &field.nearby.heard()) {
        return Err(Dropped::Flawed(flaw));
    }
    let stop = if cut { StopReason::Sentence } else { stop };
    let whole = Completion {
        text,
        stop,
        ..completion.clone()
    };
    suggestion(
        &whole,
        &field.before,
        &field.after,
        &config.for_reply(),
        Gate::Asked,
        prompt,
    )
    .ok_or(Dropped::Empty)
}

pub fn reply_suggestion(
    completion: &Completion,
    field: &FieldSnapshot,
    config: &Config,
    prompt: &str,
) -> Option<String> {
    checked_reply(completion, field, config, prompt).ok()
}
