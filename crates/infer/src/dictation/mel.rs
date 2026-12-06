use candle_transformers::models::whisper::{N_FFT, N_FRAMES, SAMPLE_RATE, audio};

use super::SpeechConfig;

const LINEAR_HZ_PER_MEL: f64 = 200.0 / 3.0;
const LOG_START_HZ: f64 = 1000.0;
const LOG_STEP_DIVISOR: f64 = 27.0;
const LOG_STEP_RATIO: f64 = 6.4;

fn log_step() -> f64 {
    LOG_STEP_RATIO.ln() / LOG_STEP_DIVISOR
}

fn hertz_to_mel(hertz: f64) -> f64 {
    let log_start_mel = LOG_START_HZ / LINEAR_HZ_PER_MEL;
    if hertz >= LOG_START_HZ {
        log_start_mel + (hertz / LOG_START_HZ).ln() / log_step()
    } else {
        hertz / LINEAR_HZ_PER_MEL
    }
}

fn mel_to_hertz(mel: f64) -> f64 {
    let log_start_mel = LOG_START_HZ / LINEAR_HZ_PER_MEL;
    if mel >= log_start_mel {
        LOG_START_HZ * ((mel - log_start_mel) * log_step()).exp()
    } else {
        mel * LINEAR_HZ_PER_MEL
    }
}

pub fn filter_bank(mels: usize) -> Vec<f32> {
    let bins = N_FFT / 2 + 1;
    let top = hertz_to_mel(SAMPLE_RATE as f64 / 2.0);
    let edges: Vec<f64> = (0..mels + 2)
        .map(|index| mel_to_hertz(top * index as f64 / (mels + 1) as f64))
        .collect();
    let mut bank = vec![0f32; mels * bins];
    for mel in 0..mels {
        let (low, centre, high) = (edges[mel], edges[mel + 1], edges[mel + 2]);
        let scale = 2.0 / (high - low);
        for bin in 0..bins {
            let hertz = bin as f64 * SAMPLE_RATE as f64 / N_FFT as f64;
            let rising = (hertz - low) / (centre - low);
            let falling = (high - hertz) / (high - centre);
            bank[mel * bins + bin] = (rising.min(falling).max(0.0) * scale) as f32;
        }
    }
    bank
}

pub fn window_of(config: &SpeechConfig, bank: &[f32], samples: &[f32]) -> Vec<f32> {
    let mel = audio::pcm_to_mel(config, samples, bank);
    let width = mel.len() / config.num_mel_bins;
    let mut window = Vec::with_capacity(config.num_mel_bins * N_FRAMES);
    for row in mel.chunks(width) {
        window.extend_from_slice(&row[..N_FRAMES.min(width)]);
        window.resize(window.len() + N_FRAMES.saturating_sub(width), 0.0);
    }
    window
}
