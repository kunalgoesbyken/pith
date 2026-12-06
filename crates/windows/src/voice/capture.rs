use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use pith_infer::{MAX_SPEECH_SECONDS, SPEECH_RATE};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eCapture, eConsole,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

const BUFFER_100NS: i64 = 1_000_000;
const POLL: Duration = Duration::from_millis(20);
const BITS: u16 = 16;
const CHANNELS: u16 = 1;
const PCM_SCALE: f32 = 32768.0;
const NO_MICROPHONE: &str = "Pith could not find a microphone.";

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureError {
    Denied,
    Failed(String),
}

impl From<windows::core::Error> for CaptureError {
    fn from(error: windows::core::Error) -> Self {
        if error.code() == E_ACCESSDENIED {
            CaptureError::Denied
        } else {
            CaptureError::Failed(error.message())
        }
    }
}

struct Flags {
    stop: AtomicBool,
    discard: AtomicBool,
    broken: AtomicBool,
}

pub struct Capture {
    flags: Arc<Flags>,
    opened: Receiver<Result<(), CaptureError>>,
    worker: JoinHandle<Vec<f32>>,
}

fn wanted_format() -> WAVEFORMATEX {
    let block = CHANNELS * BITS / 8;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SPEECH_RATE as u32,
        nAvgBytesPerSec: SPEECH_RATE as u32 * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: BITS,
        cbSize: 0,
    }
}

fn open() -> Result<(IAudioClient, IAudioCaptureClient), CaptureError> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .map_err(|_| CaptureError::Failed(NO_MICROPHONE.into()))?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = wanted_format();
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_100NS,
            0,
            &format,
            None,
        )?;
        let reader: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok((client, reader))
    }
}

fn drain(reader: &IAudioCaptureClient, samples: &mut Vec<f32>, limit: usize) -> bool {
    unsafe {
        loop {
            match reader.GetNextPacketSize() {
                Ok(0) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            if reader
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .is_err()
            {
                return false;
            }
            let room = limit.saturating_sub(samples.len()).min(frames as usize);
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                samples.resize(samples.len() + room, 0.0);
            } else {
                let pcm = std::slice::from_raw_parts(data as *const i16, room);
                samples.extend(pcm.iter().map(|&value| f32::from(value) / PCM_SCALE));
            }
            let _ = reader.ReleaseBuffer(frames);
        }
    }
}

fn record(flags: &Flags, ready: Sender<Result<(), CaptureError>>) -> Vec<f32> {
    let limit = MAX_SPEECH_SECONDS * SPEECH_RATE;
    let mut samples = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    match open() {
        Ok((client, reader)) => {
            let _ = ready.send(Ok(()));
            while !flags.stop.load(Ordering::SeqCst) && samples.len() < limit {
                std::thread::sleep(POLL);
                if !drain(&reader, &mut samples, limit) {
                    flags.broken.store(true, Ordering::SeqCst);
                    break;
                }
            }
            if !flags.broken.load(Ordering::SeqCst) {
                drain(&reader, &mut samples, limit);
            }
            unsafe {
                let _ = client.Stop();
            }
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
    unsafe {
        CoUninitialize();
    }
    if flags.discard.load(Ordering::SeqCst) {
        samples.fill(0.0);
        samples.clear();
    }
    samples
}

impl Capture {
    pub fn start() -> Result<Self, CaptureError> {
        let flags = Arc::new(Flags {
            stop: AtomicBool::new(false),
            discard: AtomicBool::new(false),
            broken: AtomicBool::new(false),
        });
        let (ready, opened) = channel();
        let worker = {
            let flags = Arc::clone(&flags);
            std::thread::Builder::new()
                .name("pith-mic".into())
                .spawn(move || record(&flags, ready))
                .map_err(|error| CaptureError::Failed(error.to_string()))?
        };
        Ok(Self {
            flags,
            opened,
            worker,
        })
    }

    pub fn opened(&self) -> Option<Result<(), CaptureError>> {
        match self.opened.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(CaptureError::Failed(NO_MICROPHONE.into())))
            }
        }
    }

    pub fn is_broken(&self) -> bool {
        self.flags.broken.load(Ordering::SeqCst)
    }

    pub fn finish(self) -> Vec<f32> {
        self.flags.stop.store(true, Ordering::SeqCst);
        self.worker.join().unwrap_or_default()
    }

    pub fn abandon(self) {
        self.flags.discard.store(true, Ordering::SeqCst);
        self.flags.stop.store(true, Ordering::SeqCst);
    }
}
