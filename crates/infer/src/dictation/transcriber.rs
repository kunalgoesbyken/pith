use std::path::Path;
use std::time::{Duration, Instant};

use candle_core::{Device, IndexOp, Tensor};
use candle_transformers::models::whisper::quantized_model::{VarBuilder, Whisper};
use candle_transformers::models::whisper::{
    EOT_TOKEN, N_FRAMES, N_SAMPLES, NO_SPEECH_THRESHOLD, NO_SPEECH_TOKENS, NO_TIMESTAMPS_TOKEN,
    SOT_TOKEN,
};

use super::files::{SPEECH_CONFIG_FILE, SPEECH_MODEL_FILE, SPEECH_TOKENIZER_FILE};
use super::mel::{filter_bank, window_of};
use super::text::spoken;
use super::vad::speech_only;
use super::vocabulary::Vocabulary;
use super::{MAX_SPEECH_SECONDS, SPEECH_RATE, SpeechConfig};

const REPEAT_LIMIT: usize = 4;
const LONGEST_REPEAT: usize = 12;
const QUIET_PEAK: f32 = 0.002;
const SHORTEST_SPEECH: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Transcript {
    pub text: String,
    pub windows: usize,
    pub heard: f64,
    pub trimming: Duration,
    pub spectrogram: Duration,
    pub encoder: Duration,
    pub decoder: Duration,
}

struct Tokens {
    start: u32,
    end: u32,
    no_timestamps: u32,
    no_speech: u32,
    blank: u32,
}

pub struct Transcriber {
    model: Whisper,
    vocabulary: Vocabulary,
    bank: Vec<f32>,
    tokens: Tokens,
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("The speech model failed: {error}")
}

fn is_quiet(samples: &[f32]) -> bool {
    samples.iter().all(|sample| sample.abs() < QUIET_PEAK)
}

fn repeated_tail(generated: &[u32]) -> Option<usize> {
    (1..=LONGEST_REPEAT).find(|length| {
        let total = length * REPEAT_LIMIT;
        generated.len() >= total
            && generated[generated.len() - total..]
                .chunks(*length)
                .all(|block| block == &generated[generated.len() - length..])
    })
}

fn best(logits: &[f32]) -> u32 {
    logits
        .iter()
        .enumerate()
        .max_by(|(_, first), (_, second)| first.total_cmp(second))
        .map_or(0, |(index, _)| index as u32)
}

fn probability(logits: &[f32], token: u32) -> f64 {
    let top = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let total: f64 = logits.iter().map(|l| f64::from(l - top).exp()).sum();
    f64::from(logits[token as usize] - top).exp() / total
}

impl Transcriber {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let config: SpeechConfig =
            serde_json::from_slice(&std::fs::read(dir.join(SPEECH_CONFIG_FILE)).map_err(failed)?)
                .map_err(failed)?;
        let vocabulary = Vocabulary::load(&dir.join(SPEECH_TOKENIZER_FILE))?;
        let no_speech = NO_SPEECH_TOKENS
            .iter()
            .find_map(|name| vocabulary.special(name).ok())
            .ok_or("The speech vocabulary has no silence token.")?;
        let tokens = Tokens {
            start: vocabulary.special(SOT_TOKEN)?,
            end: vocabulary.special(EOT_TOKEN)?,
            no_timestamps: vocabulary.special(NO_TIMESTAMPS_TOKEN)?,
            no_speech,
            blank: vocabulary.byte_token(b' ')?,
        };
        let weights =
            VarBuilder::from_gguf(dir.join(SPEECH_MODEL_FILE), &Device::Cpu).map_err(failed)?;
        let bank = filter_bank(config.num_mel_bins);
        let model = Whisper::load(&weights, config).map_err(failed)?;
        Ok(Self {
            model,
            vocabulary,
            bank,
            tokens,
        })
    }

    pub fn transcribe(&mut self, samples: &[f32]) -> Result<Transcript, String> {
        let limit = MAX_SPEECH_SECONDS * SPEECH_RATE;
        let samples = &samples[..samples.len().min(limit)];
        let started = Instant::now();
        let samples = speech_only(samples);
        let samples = samples.as_slice();
        let mut transcript = Transcript {
            trimming: started.elapsed(),
            heard: samples.len() as f64 / SPEECH_RATE as f64,
            ..Transcript::default()
        };
        let mut parts = Vec::new();
        for window in samples.chunks(N_SAMPLES) {
            let long_enough =
                window.len() as f64 / SPEECH_RATE as f64 >= SHORTEST_SPEECH.as_secs_f64();
            if !long_enough || is_quiet(window) {
                continue;
            }
            parts.push(self.window(window, &mut transcript)?);
        }
        transcript.text = parts
            .iter()
            .map(|part| spoken(part))
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        Ok(transcript)
    }

    fn window(&mut self, samples: &[f32], transcript: &mut Transcript) -> Result<String, String> {
        let started = Instant::now();
        let mels = self.model.config.num_mel_bins;
        let mel = window_of(&self.model.config, &self.bank, samples);
        let mel = Tensor::from_vec(mel, (1, mels, N_FRAMES), &Device::Cpu).map_err(failed)?;
        transcript.spectrogram += started.elapsed();
        let started = Instant::now();
        let features = self.model.encoder.forward(&mel, true).map_err(failed)?;
        transcript.encoder += started.elapsed();
        let started = Instant::now();
        let text = self.decode(&features);
        transcript.decoder += started.elapsed();
        transcript.windows += 1;
        text
    }

    fn logits_at(&self, states: &Tensor, position: usize) -> Result<Vec<f32>, String> {
        self.model
            .decoder
            .final_linear(&states.i((..1, position..position + 1)).map_err(failed)?)
            .and_then(|tensor| tensor.i(0)?.i(0)?.to_vec1())
            .map_err(failed)
    }

    fn decode(&mut self, features: &Tensor) -> Result<String, String> {
        let config = &self.model.config;
        let vocabulary_size = config.vocab_size;
        let sample_length = config.max_target_positions / 2;
        let mut tokens = vec![self.tokens.start, self.tokens.no_timestamps];
        let first = tokens.len();
        for step in 0..sample_length {
            let input = Tensor::new(tokens.as_slice(), &Device::Cpu)
                .and_then(|tensor| tensor.unsqueeze(0))
                .map_err(failed)?;
            let states = self
                .model
                .decoder
                .forward(&input, features, step == 0)
                .map_err(failed)?;
            let (_, length, _) = states.dims3().map_err(failed)?;
            if step == 0 {
                let start = self.logits_at(&states, 0)?;
                if probability(&start, self.tokens.no_speech) > NO_SPEECH_THRESHOLD {
                    return Ok(String::new());
                }
            }
            let mut logits = self.logits_at(&states, length - 1)?;
            let config = &self.model.config;
            for token in &config.suppress_tokens {
                if let Some(logit) = logits.get_mut(*token as usize) {
                    *logit = f32::NEG_INFINITY;
                }
            }
            for logit in logits
                .iter_mut()
                .take(vocabulary_size)
                .skip(self.tokens.no_timestamps as usize)
            {
                *logit = f32::NEG_INFINITY;
            }
            if step == 0 {
                logits[self.tokens.blank as usize] = f32::NEG_INFINITY;
                logits[self.tokens.end as usize] = f32::NEG_INFINITY;
            }
            let next = best(&logits);
            if next == self.tokens.end {
                break;
            }
            tokens.push(next);
            if let Some(length) = repeated_tail(&tokens[first..]) {
                tokens.truncate(tokens.len() - length * (REPEAT_LIMIT - 1));
                break;
            }
        }
        Ok(self.vocabulary.decode(&tokens[first..]))
    }
}
