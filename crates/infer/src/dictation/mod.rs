mod files;
mod mel;
mod text;
mod transcriber;
mod vad;
mod vocabulary;
mod wav;

pub use candle_transformers::models::whisper::Config as SpeechConfig;
pub use files::{SPEECH_FILES, SPEECH_FOLDER, download_speech, speech_bytes, speech_ready};
pub use text::spoken;
pub use transcriber::{Transcriber, Transcript};
pub use wav::read_wav;

pub const SPEECH_RATE: usize = candle_transformers::models::whisper::SAMPLE_RATE;
pub const MAX_SPEECH_SECONDS: usize = 60;
