use super::prompt::{CompletionRequest, Gate, build_asked, cut_to_sentences, suggestion};
use crate::recent::Recalled;
use crate::style::Primer;
use crate::{After, Completion, Config, FieldSnapshot, StopReason, sentence_end, split_partial};

const REPLY_LEAD: &str = "My reply to this message:";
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

pub fn reply_suggestion(
    completion: &Completion,
    before: &str,
    after: &After,
    config: &Config,
) -> Option<String> {
    let (text, cut) = cut_to_sentences(completion);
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
