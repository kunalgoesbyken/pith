#[cfg(feature = "testing")]
use std::path::PathBuf;

#[cfg(feature = "testing")]
use pith_infer::read_wav;

use super::capture::{Capture, CaptureError};

#[derive(Clone, Debug, Default)]
pub enum AudioInput {
    #[default]
    Microphone,
    #[cfg(feature = "testing")]
    File(PathBuf),
}

pub enum Recording {
    Microphone(Capture),
    #[cfg(feature = "testing")]
    File(Vec<f32>),
}

impl AudioInput {
    pub fn begin(&self) -> Result<Recording, CaptureError> {
        match self {
            Self::Microphone => Capture::start().map(Recording::Microphone),
            #[cfg(feature = "testing")]
            Self::File(path) => read_wav(path)
                .map(Recording::File)
                .map_err(CaptureError::Failed),
        }
    }

    pub fn is_microphone(&self) -> bool {
        matches!(self, Self::Microphone)
    }
}

impl Recording {
    pub fn opened(&self) -> Option<Result<(), CaptureError>> {
        match self {
            Self::Microphone(capture) => capture.opened(),
            #[cfg(feature = "testing")]
            Self::File(_) => Some(Ok(())),
        }
    }

    pub fn is_broken(&self) -> bool {
        match self {
            Self::Microphone(capture) => capture.is_broken(),
            #[cfg(feature = "testing")]
            Self::File(_) => false,
        }
    }

    pub fn finish(self) -> Vec<f32> {
        match self {
            Self::Microphone(capture) => capture.finish(),
            #[cfg(feature = "testing")]
            Self::File(samples) => samples,
        }
    }

    pub fn abandon(self) {
        match self {
            Self::Microphone(capture) => capture.abandon(),
            #[cfg(feature = "testing")]
            Self::File(mut samples) => samples.fill(0.0),
        }
    }
}
