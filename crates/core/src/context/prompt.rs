use super::budget::{estimate_tokens, room};
use super::figures::{FIGURE_SURE_LOGPROB, invented_figure};
use crate::recent::{RECALL_TOKENS, Recalled};
use crate::style::{Primer, STYLE_TOKENS, spaces_words};
use crate::text::suffix::fit;
use crate::{
    After, Completion, Config, FieldSnapshot, StopReason, clean_completion, one_line,
    split_partial, tail_chars, whole_sentences,
};

const SUGGESTION_SENTENCES: usize = 1;
const SUGGESTION_LINE_BREAKS: usize = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct CompletionRequest {
    pub field_id: u64,
    pub prompt: String,
    pub forced_prefix: String,
    pub max_tokens: usize,
    pub max_words: usize,
    pub max_sentences: usize,
    pub max_line_breaks: usize,
    pub min_continue_logprob: f32,
}

fn preface<'a>(title: &'a str, cues: Vec<&'a str>) -> String {
    std::iter::once(title)
        .filter(|title| !title.is_empty())
        .chain(cues)
        .collect::<Vec<_>>()
        .join("\n")
}

fn cues<'a>(field: &'a FieldSnapshot, config: &Config, used_tokens: usize) -> Vec<&'a str> {
    if !config.uses_nearby() {
        return Vec::new();
    }
    let allowed = room(config, used_tokens).min(config.nearby_tokens as usize);
    field.nearby.fit(allowed)
}

fn block<'a>(
    config: &Config,
    used_tokens: usize,
    cap: usize,
    fit: impl FnOnce(usize) -> Vec<&'a str>,
) -> String {
    fit(room(config, used_tokens).min(cap)).join(
        "
",
    )
}

pub fn build(
    field: &FieldSnapshot,
    config: &Config,
    primer: &Primer,
    recalled: &Recalled,
) -> CompletionRequest {
    let context = tail_chars(&field.before, config.context_chars);
    let (head, partial) = split_partial(context);
    let title = if config.uses_title() {
        field.window_title.trim()
    } else {
        ""
    };
    let used_tokens = estimate_tokens(title) + estimate_tokens(head);
    let preface = preface(title, cues(field, config, used_tokens));
    let used_tokens = estimate_tokens(&preface) + estimate_tokens(head);
    let examples = block(config, used_tokens, STYLE_TOKENS, |tokens| {
        primer.fit(tokens)
    });
    let used_tokens = used_tokens + estimate_tokens(&examples);
    let recollections = block(config, used_tokens, RECALL_TOKENS, |tokens| {
        recalled.fit(tokens)
    });
    let lead = [examples, preface, recollections]
        .into_iter()
        .filter(|block| !block.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let prompt = if lead.is_empty() {
        head.to_string()
    } else {
        format!("{lead}\n\n{head}")
    };
    CompletionRequest {
        field_id: field.field_id,
        prompt,
        forced_prefix: partial.to_string(),
        max_tokens: config.max_tokens,
        max_words: config.max_words,
        max_sentences: SUGGESTION_SENTENCES,
        max_line_breaks: SUGGESTION_LINE_BREAKS,
        min_continue_logprob: config.min_continue_logprob,
    }
}

fn finishes_the_word(before: &str, completion: &str) -> bool {
    let partial = split_partial(before).1.trim();
    !partial.is_empty() && spaces_words(partial) && !completion.starts_with(char::is_whitespace)
}

const SHRINK_PER_IGNORED: f32 = 0.1;
const MOST_IGNORED_COUNTED: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Asked,
    Auto { ignored_in_a_row: u32 },
}

fn confident_enough(
    completion: &Completion,
    before: &str,
    config: &Config,
    ignored_in_a_row: u32,
) -> bool {
    let floor = if finishes_the_word(before, &completion.text) {
        config.min_word_end_logprob
    } else {
        config.min_first_word_logprob
    };
    let keep = 1.0 - SHRINK_PER_IGNORED * ignored_in_a_row.min(MOST_IGNORED_COUNTED) as f32;
    let floor = floor.max(floor * keep);
    completion
        .first_word_logprob
        .is_none_or(|first| first >= floor)
}

pub(super) fn build_asked(
    field: &FieldSnapshot,
    config: &Config,
    primer: &Primer,
    recalled: &Recalled,
) -> CompletionRequest {
    let unwritten = FieldSnapshot {
        before: String::new(),
        nearby: field.nearby.for_reply(),
        ..field.clone()
    };
    build(&unwritten, &config.for_reply(), primer, recalled)
}

pub(super) fn cut_to_sentences(completion: &Completion) -> (String, bool) {
    let joined = one_line(&completion.text);
    let cut = completion.stop.is_cut();
    if cut {
        (whole_sentences(&joined).to_string(), true)
    } else {
        (joined, false)
    }
}

fn is_very_sure(completion: &Completion) -> bool {
    completion
        .mean_logprob
        .is_some_and(|mean| mean >= FIGURE_SURE_LOGPROB)
}

fn invents_a_figure(text: &str, (before, support): (&str, &str), completion: &Completion) -> bool {
    !is_very_sure(completion) && invented_figure(text, before, support).is_some()
}

pub fn confident_text(
    completion: &Completion,
    before: &str,
    after: &After,
    config: &Config,
    gate: Gate,
) -> Option<String> {
    let unsure = match gate {
        Gate::Asked => false,
        Gate::Auto { ignored_in_a_row } => {
            !confident_enough(completion, before, config, ignored_in_a_row)
        }
    };
    if completion.stop == StopReason::Cancelled || unsure {
        return None;
    }
    let text = clean_completion(&completion.text, config.max_words, completion.stop.is_cut())?;
    let text = if before.ends_with(char::is_whitespace) {
        text.trim_start().to_string()
    } else {
        text
    };
    fit(&text, after)
}

pub fn suggestion(
    completion: &Completion,
    before: &str,
    after: &After,
    config: &Config,
    gate: Gate,
    support: &str,
) -> Option<String> {
    let text = confident_text(completion, before, after, config, gate)?;
    let invented =
        matches!(gate, Gate::Auto { .. }) && invents_a_figure(&text, (before, support), completion);
    (!invented).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_word_or_trailing_space_becomes_the_forced_prefix() {
        let table = [
            (
                "Re: contract",
                "Please sign the contr",
                "Re: contract\n\nPlease sign the",
                " contr",
            ),
            ("", "Hi there ", "Hi there", " "),
        ];
        for row in table {
            let (window_title, before, prompt, forced_prefix) = row;
            let field = FieldSnapshot {
                window_title: window_title.into(),
                before: before.into(),
                ..Default::default()
            };
            let request = build(
                &field,
                &Config::default(),
                &Primer::default(),
                &Recalled::default(),
            );
            assert_eq!(
                (request.prompt.as_str(), request.forced_prefix.as_str()),
                (prompt, forced_prefix),
                "{row:?}"
            );
        }
    }
}
