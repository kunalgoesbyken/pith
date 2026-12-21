use std::time::Duration;

use pith_core::{
    Completer, Completion, CompletionRequest, StopReason, average_logprob, hide_remote,
};
use serde::Deserialize;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const API_VERSION: &str = "/v1";

pub struct RemoteCompleter {
    url: String,
    model: Option<String>,
    agent: ureq::Agent,
}

#[derive(Deserialize)]
struct Response {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    text: String,
    finish_reason: Option<String>,
    logprobs: Option<Logprobs>,
}

#[derive(Deserialize)]
struct Logprobs {
    token_logprobs: Option<Vec<Option<f32>>>,
}

impl RemoteCompleter {
    pub fn new(url: &str, model: Option<String>) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .max_redirects(0)
            .build()
            .into();
        let base = url.trim_end_matches('/');
        Self {
            url: base
                .strip_suffix(API_VERSION)
                .unwrap_or(base)
                .trim_end_matches('/')
                .to_string(),
            model,
            agent,
        }
    }
}

impl Completer for RemoteCompleter {
    fn complete(
        &mut self,
        request: &CompletionRequest,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Completion, String> {
        let mut body = serde_json::json!({
            "prompt": format!("{}{}", request.prompt, request.forced_prefix),
            "max_tokens": request.max_tokens,
            "temperature": 0,
            "stop": ["\n"],
            "logprobs": 1,
        });
        if let Some(model) = &self.model {
            body["model"] = serde_json::Value::String(model.clone());
        }
        let response: Response = self
            .agent
            .post(&format!("{}{API_VERSION}/completions", self.url))
            .send_json(&body)
            .map_err(|e| hide_remote(&e.to_string(), &self.url))?
            .body_mut()
            .read_json()
            .map_err(|e| hide_remote(&e.to_string(), &self.url))?;
        if cancelled() {
            return Ok(Completion::cancelled(0));
        }
        let choice = response
            .choices
            .into_iter()
            .next()
            .ok_or("empty response")?;
        let token_logprobs = choice
            .logprobs
            .and_then(|l| l.token_logprobs)
            .unwrap_or_default();
        let first_word_logprob = token_logprobs.first().copied().flatten();
        let logprobs: Vec<f32> = token_logprobs.into_iter().flatten().collect();
        let mean_logprob = average_logprob(logprobs.iter().sum(), logprobs.len());
        let stop = match choice.finish_reason.as_deref() {
            Some("length") => StopReason::MaxTokens,
            Some("stop") => StopReason::Newline,
            _ => StopReason::EndOfText,
        };
        Ok(Completion {
            text: choice.text,
            mean_logprob,
            first_word_logprob,
            tokens: logprobs.len(),
            prompt_tokens_evaluated: 0,
            stop,
        })
    }
}
