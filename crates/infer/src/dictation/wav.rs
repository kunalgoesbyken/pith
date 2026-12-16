use std::path::Path;

use super::SPEECH_RATE;

const RIFF: &[u8; 4] = b"RIFF";
const WAVE: &[u8; 4] = b"WAVE";
const FORMAT: &[u8; 4] = b"fmt ";
const DATA: &[u8; 4] = b"data";
const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;
const SUBFORMAT_AT: usize = 24;
const HEADER: usize = 12;
const CHUNK_HEAD: usize = 8;
const PCM_SCALE: f32 = 32768.0;

struct Layout {
    tag: u16,
    channels: usize,
    rate: usize,
    bits: usize,
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn format_tag(chunk: &[u8]) -> Option<u16> {
    match le16(chunk, 0)? {
        EXTENSIBLE => le16(chunk, SUBFORMAT_AT),
        tag => Some(tag),
    }
}

fn layout(chunk: &[u8]) -> Option<Layout> {
    Some(Layout {
        tag: format_tag(chunk)?,
        channels: usize::from(le16(chunk, 2)?),
        rate: le32(chunk, 4)? as usize,
        bits: usize::from(le16(chunk, 14)?),
    })
}

fn sample(data: &[u8], layout: &Layout, index: usize) -> Option<f32> {
    let width = layout.bits / 8;
    let bytes = data.get(index * width..(index + 1) * width)?;
    match (layout.tag, layout.bits) {
        (PCM, 16) => Some(f32::from(i16::from_le_bytes(bytes.try_into().ok()?)) / PCM_SCALE),
        (FLOAT, 32) => Some(f32::from_le_bytes(bytes.try_into().ok()?)),
        _ => None,
    }
}

fn resampled(samples: Vec<f32>, from: usize) -> Vec<f32> {
    if from == SPEECH_RATE {
        return samples;
    }
    let count = samples.len() * SPEECH_RATE / from;
    (0..count)
        .map(|index| {
            let at = index as f64 * from as f64 / SPEECH_RATE as f64;
            let whole = at as usize;
            let fraction = (at - whole as f64) as f32;
            let first = samples[whole.min(samples.len() - 1)];
            let second = samples[(whole + 1).min(samples.len() - 1)];
            first + (second - first) * fraction
        })
        .collect()
}

pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if bytes.get(..4) != Some(RIFF) || bytes.get(8..12) != Some(WAVE) {
        return Err("The audio file is not a WAV file.".into());
    }
    let mut format = None;
    let mut data = None;
    let mut at = HEADER;
    while let (Some(name), Some(size)) = (bytes.get(at..at + 4), le32(&bytes, at + 4)) {
        let body = at + CHUNK_HEAD;
        let end = (body + size as usize).min(bytes.len());
        match name {
            n if n == FORMAT => format = layout(&bytes[body..end]),
            n if n == DATA => data = Some(&bytes[body..end]),
            _ => {}
        }
        at = end + (size as usize & 1);
    }
    let (Some(layout), Some(data)) = (format, data) else {
        return Err("The audio file has no sound data.".into());
    };
    if layout.channels == 0 || layout.rate == 0 {
        return Err("The audio file has an unusable format.".into());
    }
    let frames = data.len() / (layout.bits / 8).max(1) / layout.channels;
    let mono: Option<Vec<f32>> = (0..frames)
        .map(|frame| {
            let total: Option<f32> = (0..layout.channels)
                .map(|channel| sample(data, &layout, frame * layout.channels + channel))
                .sum();
            total.map(|total| total / layout.channels as f32)
        })
        .collect();
    let mono = mono.ok_or("The audio file must be 16-bit or float WAV.")?;
    if mono.is_empty() {
        return Err("The audio file is empty.".into());
    }
    Ok(resampled(mono, layout.rate))
}
