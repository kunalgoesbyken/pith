use super::prompt::{CompletionRequest, build};
use crate::recent::Recalled;
use crate::style::Primer;
use crate::text::shorthand::adds_nothing;
use crate::{
    Completion, Config, FieldSnapshot, StopReason, one_line, sentence_end, whole_sentences,
};

const EXAMPLES: &str = "Rough notes written out as clear messages. Names, dates and numbers stay as written and nothing is added.\n\nNote: ok will do, thx\nMessage: Okay, I will do that. Thank you.\n\nNote: cant make it tmrw, pls resched\nMessage: I can't make it tomorrow. Could we please reschedule?\n\nNote: btw the report is done, lmk if u want changes\nMessage: By the way, the report is done. Let me know if you want any changes.\n\nNote: pls send the file asap\nMessage: Please send the file as soon as possible.\n\nNote: ";
const MESSAGE_LEAD: &str = "\nMessage:";
const EXPANSION_SENTENCES: usize = 3;
const MIN_ROOM_CHARS: usize = 200;
const ROOM_PER_CHAR: usize = 4;

pub(crate) fn build_expansion(
    field: &FieldSnapshot,
    config: &Config,
    note: &str,
) -> CompletionRequest {
    let unwritten = FieldSnapshot {
        before: String::new(),
        nearby: field.nearby.for_reply(),
        ..field.clone()
    };
    let base = build(
        &unwritten,
        &config.for_reply(),
        &Primer::default(),
        &Recalled::default(),
    );
    CompletionRequest {
        prompt: format!("{}{EXAMPLES}{note}{MESSAGE_LEAD}", base.prompt),
        forced_prefix: String::new(),
        max_sentences: EXPANSION_SENTENCES,
        max_line_breaks: 0,
        ..base
    }
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn expansion(completion: &Completion, note: &str) -> Option<String> {
    if completion.stop == StopReason::Cancelled {
        return None;
    }
    let joined = one_line(&completion.text);
    let cut = matches!(
        completion.stop,
        StopReason::MaxTokens | StopReason::LowConfidence
    );
    let text = if cut {
        whole_sentences(&joined).trim()
    } else {
        joined.trim()
    };
    let room = (note.chars().count() * ROOM_PER_CHAR).max(MIN_ROOM_CHARS);
    let usable = !text.is_empty()
        && (!cut || sentence_end(text).is_some())
        && text.chars().count() <= room
        && plain(text) != plain(note)
        && adds_nothing(note, text);
    usable.then(|| text.to_string())
}
