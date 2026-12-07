const RATE: usize = 16_000;
const HEADER_BYTES: u32 = 44;
const BITS: u16 = 16;
const PCM_MAX: f32 = 32767.0;
const NOISE_DB: f32 = 15.0;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

pub fn normalized(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(|word| word.replace('\'', "").to_lowercase())
        .collect()
}

pub fn word_error_rate(expected: &str, heard: &str) -> f64 {
    let (reference, hypothesis) = (normalized(expected), normalized(heard));
    if reference.is_empty() {
        return f64::from(u8::from(!hypothesis.is_empty()));
    }
    let mut row: Vec<usize> = (0..=hypothesis.len()).collect();
    for (i, word) in reference.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, other) in hypothesis.iter().enumerate() {
            let above = row[j + 1];
            let cost = usize::from(word != other);
            row[j + 1] = (diagonal + cost).min(above + 1).min(row[j] + 1);
            diagonal = above;
        }
    }
    row[hypothesis.len()] as f64 / reference.len() as f64
}

struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64) as f32
    }

    fn gaussian(&mut self) -> f32 {
        let (first, second) = (self.uniform().max(f32::MIN_POSITIVE), self.uniform());
        (-2.0 * first.ln()).sqrt() * (std::f32::consts::TAU * second).cos()
    }
}

pub fn with_noise(samples: &[f32]) -> Vec<f32> {
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
    let level = (power.sqrt() / 10f32.powf(NOISE_DB / 20.0)).max(f32::MIN_POSITIVE);
    let mut noise = Noise(SEED);
    samples
        .iter()
        .map(|sample| (sample + level * noise.gaussian()).clamp(-1.0, 1.0))
        .collect()
}

pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut bytes = Vec::with_capacity((HEADER_BYTES + data) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(HEADER_BYTES - 8 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&(RATE as u32).to_le_bytes());
    bytes.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&BITS.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&((sample * PCM_MAX) as i16).to_le_bytes());
    }
    bytes
}

const NOISE_SECONDS: usize = 4;
const NOISE_LEVEL: f32 = 0.08;
const HUM_HZ: f32 = 120.0;
const SYLLABLE_HZ: f32 = 4.0;
const CLICK_GAP: usize = RATE * 2 / 5;
const CLICK_LENGTH: usize = RATE / 50;

pub fn noise_clips() -> Vec<(&'static str, Vec<f32>)> {
    let length = RATE * NOISE_SECONDS;
    let mut noise = Noise(SEED);
    let white: Vec<f32> = (0..length)
        .map(|_| NOISE_LEVEL * noise.gaussian())
        .collect();
    let hum: Vec<f32> = (0..length)
        .map(|at| {
            let phase = std::f32::consts::TAU * HUM_HZ * at as f32 / RATE as f32;
            NOISE_LEVEL * phase.sin() + 0.2 * NOISE_LEVEL * noise.gaussian()
        })
        .collect();
    let mut smooth = 0.0f32;
    let babble: Vec<f32> = (0..length)
        .map(|at| {
            smooth = 0.9 * smooth + 0.1 * noise.gaussian();
            let beat = std::f32::consts::TAU * SYLLABLE_HZ * at as f32 / RATE as f32;
            4.0 * NOISE_LEVEL * smooth * (0.5 + 0.5 * beat.sin())
        })
        .collect();
    let clicks: Vec<f32> = (0..length)
        .map(|at| {
            let inside = at % CLICK_GAP;
            if inside < CLICK_LENGTH {
                let fade = 1.0 - inside as f32 / CLICK_LENGTH as f32;
                3.0 * NOISE_LEVEL * fade * noise.gaussian()
            } else {
                0.05 * NOISE_LEVEL * noise.gaussian()
            }
        })
        .collect();
    vec![
        ("white noise", white),
        ("120 Hz hum", hum),
        ("syllable-rate babble", babble),
        ("clicks", clicks),
    ]
}
