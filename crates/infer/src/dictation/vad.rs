use earshot::Detector;

use super::SPEECH_RATE;

const FRAME: usize = 256;
const THRESHOLD: f32 = 0.5;
const ONSET_MS: usize = 60;
const PREFILL_MS: usize = 450;
const HANGOVER_MS: usize = 450;

fn frames_of(milliseconds: usize) -> usize {
    (milliseconds * SPEECH_RATE / 1000).div_ceil(FRAME)
}

fn voiced_frames(samples: &[f32]) -> Vec<bool> {
    let mut detector = Detector::default_boxed();
    let (frames, _) = samples.as_chunks::<FRAME>();
    frames
        .iter()
        .map(|chunk| {
            let frame = chunk.map(|sample| sample.clamp(-1.0, 1.0));
            detector.predict(frame).as_f32() >= THRESHOLD
        })
        .collect()
}

fn kept_frames(voiced: &[bool]) -> Vec<bool> {
    let (onset, prefill, hangover) = (
        frames_of(ONSET_MS),
        frames_of(PREFILL_MS),
        frames_of(HANGOVER_MS),
    );
    let mut kept = vec![false; voiced.len()];
    let (mut run, mut remaining, mut speaking) = (0, 0, false);
    for (index, &voice) in voiced.iter().enumerate() {
        run = if voice { run + 1 } else { 0 };
        if speaking {
            if voice {
                remaining = hangover;
                kept[index] = true;
            } else if remaining > 0 {
                remaining -= 1;
                kept[index] = true;
            } else {
                speaking = false;
            }
        } else if run >= onset {
            speaking = true;
            remaining = hangover;
            kept[index.saturating_sub(prefill)..=index].fill(true);
        }
    }
    kept
}

pub fn speech_only(samples: &[f32]) -> Vec<f32> {
    let kept = kept_frames(&voiced_frames(samples));
    let (frames, _) = samples.as_chunks::<FRAME>();
    frames
        .iter()
        .zip(kept)
        .filter(|(_, keep)| *keep)
        .flat_map(|(chunk, _)| chunk.iter().copied())
        .collect()
}
