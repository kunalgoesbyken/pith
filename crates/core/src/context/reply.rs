use super::prompt::{CompletionRequest, Gate, build, suggestion};
use crate::recent::Recalled;
use crate::style::Primer;
use crate::{
    After, Completion, Config, FieldSnapshot, StopReason, one_line, sentence_end, split_partial,
    whole_sentences,
};

const REPLY_LEAD: &str = "My reply to this message:";
const REPLY_SENTENCES: usize = 3;
const REPLY_LINE_BREAKS: usize = 2;

pub fn build_reply(field: &FieldSnapshot, config: &Config, primer: &Primer) -> CompletionRequest {
    let (typed, partial) = split_partial(&field.before);
    let unwritten = FieldSnapshot {
        before: String::new(),
        nearby: field.nearby.for_reply(),
        ..field.clone()
    };
    let base = build(
        &unwritten,
        &config.for_reply(),
        primer,
        &Recalled::default(),
    );
    CompletionRequest {
        prompt: format!("{}{REPLY_LEAD}\n{typed}", base.prompt),
        forced_prefix: partial.to_string(),
        max_sentences: REPLY_SENTENCES,
        max_line_breaks: REPLY_LINE_BREAKS,
        ..base
    }
}

pub fn reply_suggestion(
    completion: &Completion,
    before: &str,
    after: &After,
    config: &Config,
) -> Option<String> {
    let joined = one_line(&completion.text);
    let cut = matches!(
        completion.stop,
        StopReason::MaxTokens | StopReason::LowConfidence
    );
    let text = if cut {
        whole_sentences(&joined).to_string()
    } else {
        joined
    };
    let stop = if cut && sentence_end(&text).is_some() {
        StopReason::Sentence
    } else {
        completion.stop
    };
    let whole = Completion {
        text,
        stop,
        ..completion.clone()
    };
    suggestion(&whole, before, after, &config.for_reply(), Gate::Asked)
}
