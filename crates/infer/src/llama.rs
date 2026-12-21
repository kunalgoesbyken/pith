use std::num::NonZeroU32;
use std::ops::Range;
use std::path::Path;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::{LlamaBackendDeviceType, list_llama_ggml_backend_devices};
use pith_core::{
    Completer, Completion, CompletionRequest, InferenceRuntime, LINE_BREAKS, SentenceEnd,
    StopReason, average_logprob, exceeds_words, sentence_end,
};

use crate::sampling::{FirstWord, log_sum_exp, reusable_prefix, valid_utf8_prefix};
use crate::slots::Slots;

const BATCH: usize = 64;
const FIELD_SLOTS: usize = 2;
const DEFAULT_FIELD: u64 = 0;
const MIN_CONTEXT_TOKENS: u32 = 256;
const PROMPT_HEADROOM_TOKENS: usize = 16;
const GENERATION_SLACK_TOKENS: usize = 8;
const WORKING_SEQ: i32 = 0;
const CHECKPOINT_SEQ: i32 = 1;
const CHECKPOINT_TAIL_TOKENS: usize = 4;

pub struct LlamaModelHandle {
    model: LlamaModel,
    pieces: Vec<Vec<u8>>,
    blocked: Vec<bool>,
    backend: LlamaBackend,
}

impl LlamaModelHandle {
    pub fn load_with_runtime(path: &Path, runtime: InferenceRuntime) -> Result<Self, String> {
        if runtime == InferenceRuntime::Gpu && !crate::GPU_ENABLED {
            return Err("this build does not include GPU support".into());
        }
        let mut backend = LlamaBackend::init().map_err(|e| e.to_string())?;
        backend.void_logs();
        let params = LlamaModelParams::default().with_use_mmap(false);
        let params = match runtime {
            InferenceRuntime::Cpu => params.with_n_gpu_layers(0).with_devices(&[]),
            InferenceRuntime::Gpu => {
                let device = list_llama_ggml_backend_devices()
                    .into_iter()
                    .filter(|device| {
                        matches!(
                            device.device_type,
                            LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu
                        )
                    })
                    .max_by_key(|device| {
                        (
                            device.device_type == LlamaBackendDeviceType::Gpu,
                            device.memory_free,
                        )
                    })
                    .ok_or("no supported GPU was found")?;
                pith_core::log(&format!(
                    "loading on {} ({})",
                    device.description, device.name
                ));
                params
                    .with_n_gpu_layers(u32::MAX)
                    .with_devices(&[device.index])
            }
        }
        .map_err(|e| e.to_string())?;
        let model =
            LlamaModel::load_from_file(&backend, path, &params).map_err(|e| e.to_string())?;
        let vocab = model.vocab();
        let mut pieces = Vec::new();
        let mut blocked = Vec::new();
        for token in vocab.tokens() {
            pieces.push(vocab.token_to_piece(token, false, None));
            blocked.push(vocab.is_control(token) && !vocab.is_eog(token));
        }
        Ok(Self {
            backend,
            model,
            pieces,
            blocked,
        })
    }

    pub fn session(&self, threads: usize, context_tokens: u32) -> Result<LlamaSession<'_>, String> {
        let mut slots = Slots::new(FIELD_SLOTS);
        slots.acquire(DEFAULT_FIELD, || self.slot(threads, context_tokens))?;
        Ok(LlamaSession {
            handle: self,
            threads,
            context_tokens,
            slots,
            batch: LlamaBatch::new(BATCH, 1),
        })
    }

    fn slot(&self, threads: usize, context_tokens: u32) -> Result<Slot<'_>, String> {
        let threads = i32::try_from(threads.max(1)).unwrap_or(1);
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(context_tokens.max(MIN_CONTEXT_TOKENS)))
            .with_n_batch(BATCH as u32)
            .with_n_ubatch(BATCH as u32)
            .with_type_k(KvCacheType::Q8_0)
            .with_type_v(KvCacheType::Q8_0)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let checkpoints = self.model.is_recurrent() || self.model.is_hybrid();
        let params = if checkpoints {
            params.with_n_seq_max(2).with_kv_unified(true)
        } else {
            params
        };
        let ctx = self
            .model
            .new_context(&self.backend, params)
            .map_err(|e| e.to_string())?;
        Ok(Slot {
            ctx,
            cached: Vec::new(),
            cursor: 0,
            checkpoints,
        })
    }

    fn tokenize(&self, prompt: &str) -> Vec<LlamaToken> {
        let vocab = self.model.vocab();
        let mut tokens = vocab.tokenize(prompt.as_bytes(), true, false);
        if tokens.is_empty() {
            tokens = vocab.tokenize(b"\n", false, false);
        }
        tokens
    }

    fn prompt_tokens(
        &self,
        request: &CompletionRequest,
        context: usize,
    ) -> (Vec<LlamaToken>, Vec<u8>) {
        let mut typed = self
            .model
            .vocab()
            .tokenize(request.forced_prefix.as_bytes(), false, false);
        let healed = typed
            .pop()
            .map(|last| self.pieces[last.0 as usize].clone())
            .unwrap_or_default();
        let mut tokens = self.tokenize(&request.prompt);
        let budget = context
            .saturating_sub(request.max_tokens + PROMPT_HEADROOM_TOKENS + typed.len())
            .max(1);
        if tokens.len() > budget {
            let step = (budget / 2).max(1);
            let excess = tokens.len() - budget;
            let start = usize::from(tokens.first() == Some(&self.model.vocab().bos()));
            tokens.drain(start..start + excess.div_ceil(step) * step);
        }
        tokens.extend(typed);
        (tokens, healed)
    }

    fn pick(&self, logits: &[f32], remaining: &[u8]) -> Option<(LlamaToken, f32)> {
        let vocab = self.model.vocab();
        let mut allowed = Vec::new();
        let mut best: Option<(usize, f32)> = None;
        for (id, logit) in logits.iter().enumerate() {
            if self.blocked.get(id).copied().unwrap_or(true) {
                continue;
            }
            if !remaining.is_empty() {
                let piece = self.pieces.get(id).map(Vec::as_slice).unwrap_or_default();
                if !piece.starts_with(remaining) || vocab.is_eog(LlamaToken(id as i32)) {
                    continue;
                }
                allowed.push(*logit);
            }
            if best.is_none_or(|(_, b)| *logit > b) {
                best = Some((id, *logit));
            }
        }
        let lse = if remaining.is_empty() {
            log_sum_exp(logits)
        } else {
            log_sum_exp(&allowed)
        };
        best.map(|(id, logit)| (LlamaToken(id as i32), logit - lse))
    }
}

struct Slot<'a> {
    ctx: LlamaContext<'a>,
    cached: Vec<LlamaToken>,
    cursor: usize,
    checkpoints: bool,
}

impl Slot<'_> {
    fn trim(&mut self, tokens: &[LlamaToken]) -> Result<usize, String> {
        let mut keep = reusable_prefix(&self.cached, tokens);
        let trimmed = self
            .ctx
            .clear_kv_cache_seq(Some(WORKING_SEQ.cast_unsigned()), Some(keep as u32), None)
            .map_err(|e| e.to_string())?;
        if !trimmed {
            self.ctx.clear_kv_cache();
            keep = 0;
        }
        self.cached.truncate(keep);
        Ok(keep)
    }

    fn restore(&mut self, tokens: &[LlamaToken]) -> Result<usize, String> {
        let keep = reusable_prefix(&self.cached, tokens);
        if keep == 0 || keep < self.cached.len() {
            self.ctx.clear_kv_cache();
            self.cached.clear();
            return Ok(0);
        }
        self.ctx
            .clear_kv_cache_seq(Some(WORKING_SEQ.cast_unsigned()), None, None)
            .map_err(|e| e.to_string())?;
        self.ctx
            .copy_kv_cache_seq(CHECKPOINT_SEQ, WORKING_SEQ, None, None)
            .map_err(|e| e.to_string())?;
        Ok(keep)
    }

    fn checkpoint(&mut self, prefix: &[LlamaToken]) -> Result<(), String> {
        self.cached.clear();
        self.ctx
            .clear_kv_cache_seq(Some(CHECKPOINT_SEQ.cast_unsigned()), None, None)
            .map_err(|e| e.to_string())?;
        self.ctx
            .copy_kv_cache_seq(WORKING_SEQ, CHECKPOINT_SEQ, None, None)
            .map_err(|e| e.to_string())?;
        self.cached.extend_from_slice(prefix);
        Ok(())
    }

    fn decode(
        &mut self,
        batch: &mut LlamaBatch<'static>,
        tokens: &[LlamaToken],
        range: Range<usize>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, String> {
        for chunk_start in range.clone().step_by(BATCH) {
            if cancelled() {
                return Ok(false);
            }
            let chunk_end = (chunk_start + BATCH).min(range.end);
            batch.clear();
            for (position, token) in tokens.iter().enumerate().take(chunk_end).skip(chunk_start) {
                let last = position + 1 == tokens.len();
                batch
                    .add(*token, position as i32, &[WORKING_SEQ], last)
                    .map_err(|e| e.to_string())?;
            }
            self.ctx.decode(batch).map_err(|e| e.to_string())?;
            if !self.checkpoints {
                self.cached
                    .extend_from_slice(&tokens[chunk_start..chunk_end]);
            }
        }
        Ok(true)
    }

    fn evaluate(
        &mut self,
        batch: &mut LlamaBatch<'static>,
        tokens: &[LlamaToken],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<usize>, String> {
        let keep = if self.checkpoints {
            self.restore(tokens)?
        } else {
            self.trim(tokens)?
        };
        let split = if self.checkpoints {
            tokens
                .len()
                .saturating_sub(CHECKPOINT_TAIL_TOKENS)
                .max(keep)
        } else {
            keep
        };
        if split > keep {
            if !self.decode(batch, tokens, keep..split, cancelled)? {
                return Ok(None);
            }
            self.checkpoint(&tokens[..split])?;
        }
        if !self.decode(batch, tokens, split..tokens.len(), cancelled)? {
            return Ok(None);
        }
        self.cursor = tokens.len();
        Ok(Some(tokens.len() - keep))
    }

    fn append(&mut self, batch: &mut LlamaBatch<'static>, token: LlamaToken) -> Result<(), String> {
        batch.clear();
        batch
            .add(token, self.cursor as i32, &[WORKING_SEQ], true)
            .map_err(|e| e.to_string())?;
        self.ctx.decode(batch).map_err(|e| e.to_string())?;
        self.cursor += 1;
        if !self.checkpoints {
            self.cached.push(token);
        }
        Ok(())
    }
}

pub struct LlamaSession<'a> {
    handle: &'a LlamaModelHandle,
    threads: usize,
    context_tokens: u32,
    slots: Slots<Slot<'a>>,
    batch: LlamaBatch<'static>,
}

impl LlamaSession<'_> {
    pub fn count_tokens(&self, text: &str) -> usize {
        self.handle.tokenize(text).len()
    }

    fn prefill(
        &mut self,
        request: &CompletionRequest,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(usize, Vec<u8>)>, String> {
        let Self {
            handle,
            threads,
            context_tokens,
            slots,
            batch,
        } = self;
        let slot = slots.acquire(request.field_id, || handle.slot(*threads, *context_tokens))?;
        let (tokens, healed) = handle.prompt_tokens(request, slot.ctx.n_ctx() as usize);
        Ok(slot
            .evaluate(batch, &tokens, cancelled)?
            .map(|evaluated| (evaluated, healed)))
    }
}

impl Completer for LlamaSession<'_> {
    fn complete(
        &mut self,
        request: &CompletionRequest,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Completion, String> {
        let Some((evaluated, mut remaining)) = self.prefill(request, cancelled)? else {
            return Ok(Completion::cancelled(0));
        };
        let Self {
            handle,
            threads,
            context_tokens,
            slots,
            batch,
        } = self;
        let slot = slots.acquire(request.field_id, || handle.slot(*threads, *context_tokens))?;
        let mut output: Vec<u8> = Vec::new();
        let mut logprob_sum = 0.0f32;
        let mut first_word = FirstWord::default();
        let mut scored = 0usize;
        let mut produced = 0usize;
        let mut logits_index = batch.n_tokens() - 1;
        let mut awaiting_space = false;
        let mut sentences = 0usize;
        let mut counted = 0usize;
        let stop = loop {
            if cancelled() {
                return Ok(Completion::cancelled(evaluated));
            }
            if produced >= request.max_tokens + GENERATION_SLACK_TOKENS
                || scored >= request.max_tokens
            {
                break if awaiting_space {
                    StopReason::Sentence
                } else {
                    StopReason::MaxTokens
                };
            }
            let logits = slot.ctx.get_logits_ith(logits_index);
            let Some((token, logprob)) = handle.pick(logits, &remaining) else {
                break StopReason::EndOfText;
            };
            if handle.model.vocab().is_eog(token) {
                break StopReason::EndOfText;
            }
            let piece = handle.pieces[token.0 as usize].clone();
            if awaiting_space && piece.first().is_some_and(u8::is_ascii_whitespace) {
                sentences += 1;
                counted = valid_utf8_prefix(&output).len();
                if sentences >= request.max_sentences {
                    break StopReason::Sentence;
                }
            }
            awaiting_space = false;
            let forced = !remaining.is_empty();
            let written = output.len();
            if forced {
                output.extend_from_slice(&piece[remaining.len()..]);
                remaining.clear();
            } else {
                let worded = valid_utf8_prefix(&output).contains(char::is_alphanumeric);
                if worded && logprob < request.min_continue_logprob {
                    break StopReason::LowConfidence;
                }
                output.extend_from_slice(&piece);
            }
            if !forced || !output.is_empty() {
                first_word.add(&output[..written], &piece, logprob);
                logprob_sum += logprob;
                scored += 1;
            }
            produced += 1;
            let text = valid_utf8_prefix(&output);
            let line_end = text
                .match_indices(LINE_BREAKS)
                .nth(request.max_line_breaks)
                .map(|(index, _)| index);
            if let Some(newline) = line_end {
                output.truncate(newline);
                break StopReason::Newline;
            }
            if text[counted..].contains(char::is_alphanumeric) {
                match sentence_end(text) {
                    Some(SentenceEnd::Closed) => {
                        sentences += 1;
                        counted = text.len();
                        if sentences >= request.max_sentences {
                            break StopReason::Sentence;
                        }
                    }
                    Some(SentenceEnd::NeedsSpace) => awaiting_space = true,
                    None => {}
                }
            }
            if exceeds_words(text, request.max_words) {
                break StopReason::WordLimit;
            }
            slot.append(batch, token)?;
            logits_index = 0;
        };
        let text = valid_utf8_prefix(&output).to_string();
        Ok(Completion {
            text,
            mean_logprob: average_logprob(logprob_sum, scored),
            first_word_logprob: first_word.mean(),
            tokens: produced,
            prompt_tokens_evaluated: evaluated,
            stop,
        })
    }

    fn warm(&mut self, request: &CompletionRequest, cancelled: &dyn Fn() -> bool) {
        let _ = self.prefill(request, cancelled);
    }
}
