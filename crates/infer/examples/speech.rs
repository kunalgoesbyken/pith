use std::path::PathBuf;
use std::time::Instant;

use pith_infer::{Transcriber, download_speech, read_wav};

const USAGE: &str = "usage: speech <model dir> <clip.wav>";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, clip] = args.as_slice() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let dir = PathBuf::from(dir);
    download_speech(&dir, &|| false, &|transfer| {
        eprintln!("{}", transfer.describe());
    })
    .expect("download the speech model");
    let loaded = Instant::now();
    let mut transcriber = Transcriber::load(&dir).expect("load the speech model");
    println!("load: {} ms", loaded.elapsed().as_millis());
    let samples = read_wav(&PathBuf::from(clip)).expect("read the clip");
    let started = Instant::now();
    let transcript = transcriber.transcribe(&samples).expect("transcribe");
    println!(
        "{:.1} s of audio, {:.1} s kept by the voice detector, {} ms in all (trimming {} ms, spectrogram {} ms, encoder {} ms, decoder {} ms)",
        samples.len() as f64 / pith_infer::SPEECH_RATE as f64,
        transcript.heard,
        started.elapsed().as_millis(),
        transcript.trimming.as_millis(),
        transcript.spectrogram.as_millis(),
        transcript.encoder.as_millis(),
        transcript.decoder.as_millis()
    );
    println!("{}", transcript.text);
}
