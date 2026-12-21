use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pith_core::{Chord, FieldSnapshot, Placement, Transfer, is_redacted, log};
use pith_infer::{
    MAX_SPEECH_SECONDS, SPEECH_FOLDER, SPEECH_RATE, Transcriber, Transcript, download_speech,
};

use super::fetch::Fetch;
use super::{App, Inbound, TIMER_DICTATE, TIMER_DICTATE_IDLE};
use crate::input::keys::key_down;
use crate::settings::DictationView;
use crate::voice::{AudioInput, CaptureError, Recording};

const WATCH_MS: u32 = 25;
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const SHORTEST_HOLD: Duration = Duration::from_millis(400);
const LONGEST_TEXT_CHARS: usize = 4000;
const LISTENING: &str = "Listening";
const LISTENING_LOCKED: &str = "Listening, press the key again to finish, Esc to cancel";
const WRITING: &str = "Writing it out";
const NOT_READY: &str = "Dictation is still getting ready.";
const PAUSED: &str = "Pith is paused, so it will not dictate.";
const NO_FIELD: &str = "Click in a text box first, then hold the dictation key.";
const PRIVATE_FIELD: &str =
    "Pith does not dictate into password fields or apps you turned it off in.";
const MICROPHONE_BLOCKED: &str = "Windows is blocking the microphone for desktop apps. Allow it in Settings, Privacy, Microphone.";
const NOTHING_HEARD: &str = "Pith did not hear any words. If this keeps happening, check that Windows allows desktop apps to use the microphone.";
const PAUSED_WHILE_WRITING: &str =
    "Pith was paused while it wrote, so the words were not inserted.";
const FIELD_CHANGED: &str =
    "The text box changed while Pith was writing, so the words were not inserted.";
const WRITE_FAILED: &str = "Pith could not turn the sound into words.";
const STILL_WRITING: &str = "Pith is still writing the last dictation. Try again in a moment.";
const MICROPHONE_LOST: &str =
    "The microphone stopped working. Check that it is connected and try again.";
const MICROPHONE_SLOW: &str =
    "The microphone did not start. Check that it is connected and try again.";

pub enum Voice {
    Downloading(Transfer),
    Loading,
    Ready(Arc<Speech>),
    Failed(String),
}

pub enum VoiceEvent {
    Downloading(Transfer),
    Loading,
    Ready(Arc<Speech>),
    Failed(String),
}

pub struct Speech {
    dir: PathBuf,
    model: Mutex<Option<Transcriber>>,
}

impl Speech {
    fn loaded(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            dir: dir.to_path_buf(),
            model: Mutex::new(Some(Transcriber::load(dir)?)),
        })
    }

    fn warm(&self) {
        let mut slot = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_none() {
            match Transcriber::load(&self.dir) {
                Ok(model) => *slot = Some(model),
                Err(reason) => log(&format!("speech model not loaded: {reason}")),
            }
        }
    }

    fn unload(&self) -> bool {
        match self.model.try_lock() {
            Ok(mut slot) => slot.take().is_some(),
            Err(_) => false,
        }
    }

    fn write(&self, samples: &mut [f32]) -> Result<Spoken, String> {
        let started = Instant::now();
        let mut slot = self.model.lock().unwrap_or_else(PoisonError::into_inner);
        let model = match slot.take() {
            Some(model) => model,
            None => Transcriber::load(&self.dir)?,
        };
        let transcript = slot.insert(model).transcribe(samples);
        samples.fill(0.0);
        transcript.map(|transcript| Spoken {
            text: transcript.text.clone(),
            transcript,
            took: started.elapsed(),
        })
    }
}

pub struct Spoken {
    pub text: String,
    pub transcript: Transcript,
    pub took: Duration,
}

enum Step {
    Stop,
    Wait,
    Opened,
    Locked,
    Finish,
    Abort(String),
}

struct Target {
    field_id: u64,
    app: String,
    space_first: bool,
    placement: Option<Placement>,
}

enum Phase {
    Idle,
    Reading {
        since: Instant,
        chord: Chord,
    },
    Listening {
        recording: Recording,
        since: Instant,
        target: Target,
        chord: Chord,
        locked: bool,
        open: bool,
    },
    Writing {
        job: u64,
        target: Target,
    },
}

pub struct Dictation {
    voice: Option<Voice>,
    fetch: Fetch,
    input: AudioInput,
    phase: Phase,
    field: Option<FieldSnapshot>,
    job: u64,
    key_reported: bool,
}

impl Dictation {
    pub fn new(input: AudioInput) -> Self {
        Self {
            voice: None,
            fetch: Fetch::default(),
            input,
            phase: Phase::Idle,
            field: None,
            job: 0,
            key_reported: false,
        }
    }

    pub fn remember_field(&mut self, snapshot: Option<&FieldSnapshot>) {
        if self.voice.is_some() {
            self.field = snapshot.cloned();
        }
    }

    pub fn view(&self) -> DictationView {
        match &self.voice {
            None => DictationView::Off,
            Some(Voice::Downloading(transfer)) => DictationView::Downloading(*transfer),
            Some(Voice::Loading) => DictationView::Loading,
            Some(Voice::Ready(_)) => DictationView::Ready,
            Some(Voice::Failed(reason)) => DictationView::Failed(reason.clone()),
        }
    }

    fn transcriber(&self) -> Option<Arc<Speech>> {
        match &self.voice {
            Some(Voice::Ready(transcriber)) => Some(Arc::clone(transcriber)),
            _ => None,
        }
    }

    fn is_busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    fn listening_target(&self) -> Option<Placement> {
        match &self.phase {
            Phase::Listening { target, .. } => target.placement,
            _ => None,
        }
    }

    pub fn release(&mut self) {
        self.fetch.cancel();
        self.voice = None;
    }

    pub fn finish_by(&mut self, deadline: Instant) {
        self.fetch.finish_by(deadline);
    }

    fn is_locked(&self) -> bool {
        matches!(self.phase, Phase::Listening { locked: true, .. })
    }

    fn is_listening(&self) -> bool {
        matches!(self.phase, Phase::Listening { .. })
    }
}

fn target_of(field: &FieldSnapshot) -> Target {
    let after_word = field
        .before
        .chars()
        .last()
        .is_some_and(|last| !last.is_whitespace());
    let before_gap = field
        .after
        .text()
        .chars()
        .next()
        .is_none_or(char::is_whitespace);
    let space_first = after_word && before_gap;
    Target {
        field_id: field.field_id,
        app: field.app.clone(),
        space_first,
        placement: field.placement,
    }
}

fn inserted(target: &Target, text: &str) -> String {
    let capped: String = text.chars().take(LONGEST_TEXT_CHARS).collect();
    if target.space_first {
        format!(" {capped}")
    } else {
        capped
    }
}

impl App {
    pub(super) fn dictation_view_changed(&mut self) {
        let view = match self.dictation.view() {
            DictationView::Ready if self.keyboard.dictate_blocked() => DictationView::KeyInUse,
            view => view,
        };
        self.presenter.set_dictation(view);
        self.refresh();
    }

    pub(super) fn sync_dictation(&mut self) {
        let wanted = self.prefs.saved().uses_dictation();
        match (wanted, self.dictation.voice.is_some()) {
            (true, false) => self.start_voice(),
            (false, true) => self.stop_voice(),
            _ => {}
        }
        self.hold_dictation_key();
        self.dictation_view_changed();
    }

    fn hold_dictation_key(&mut self) -> bool {
        let ready = self.dictation.transcriber().is_some();
        self.keyboard.set_dictate(ready);
        let blocked = self.keyboard.dictate_blocked();
        if blocked && !self.dictation.key_reported {
            let key = self
                .prefs
                .saved()
                .dictate_key
                .map_or(String::new(), |key| key.label());
            self.presenter.notify(&format!(
                "Another program is using {key}, so dictation does nothing. Pick another dictation key in Settings, Shortcuts."
            ));
        }
        self.dictation.key_reported = blocked;
        ready
    }

    pub(super) fn retry_dictation(&mut self) {
        if matches!(self.dictation.voice, Some(Voice::Failed(_))) {
            self.start_voice();
        }
    }

    fn start_voice(&mut self) {
        let Some(dir) = self.data_dir.as_deref().map(|dir| dir.join(SPEECH_FOLDER)) else {
            return;
        };
        self.dictation.voice = Some(Voice::Downloading(Transfer::default()));
        let inbox = self.inbox.clone();
        self.dictation.fetch.start(move |epoch, cancel| {
            let post = |event| inbox.post(Inbound::Voice(epoch, event));
            post(VoiceEvent::from(load_voice(&dir, cancel, &post)));
        });
        self.dictation_view_changed();
    }

    fn stop_voice(&mut self) {
        self.dictation.fetch.cancel();
        self.dictation.voice = None;
        self.abandon_dictation();
        self.dictation_view_changed();
    }

    pub(super) fn voice_event(&mut self, epoch: u64, event: VoiceEvent) {
        if epoch != self.dictation.fetch.epoch() || self.dictation.voice.is_none() {
            return;
        }
        self.dictation.voice = Some(match event {
            VoiceEvent::Downloading(transfer) => Voice::Downloading(transfer),
            VoiceEvent::Loading => Voice::Loading,
            VoiceEvent::Ready(transcriber) => Voice::Ready(transcriber),
            VoiceEvent::Failed(reason) => {
                log(&format!("speech model not ready: {reason}"));
                Voice::Failed(reason)
            }
        });
        if self.hold_dictation_key() {
            self.arm_unload();
        }
        self.dictation_view_changed();
    }

    pub(super) fn dictation_listening(&self) -> bool {
        self.dictation.is_listening()
    }

    pub(super) fn dictate_pressed(&mut self, chord: Chord) {
        if matches!(self.dictation.phase, Phase::Listening { locked: true, .. }) {
            self.finish_listening();
            return;
        }
        if matches!(self.dictation.phase, Phase::Writing { .. }) {
            self.presenter.notify(STILL_WRITING);
            return;
        }
        if self.dictation.is_busy() {
            return;
        }
        if self.dictation.transcriber().is_none() {
            self.presenter.notify(NOT_READY);
            return;
        }
        if self.prefs.paused() || !self.prefs.saved().enabled {
            self.presenter.notify(PAUSED);
            return;
        }
        self.dictation.phase = Phase::Reading {
            since: Instant::now(),
            chord,
        };
        self.queue_dictation(chord);
    }

    fn notify_capture_error(&self, error: CaptureError) {
        match error {
            CaptureError::Denied => self.presenter.notify(MICROPHONE_BLOCKED),
            CaptureError::Failed(reason) => {
                log(&format!("microphone not opened: {reason}"));
                self.presenter.notify(&reason);
            }
        }
    }

    pub(super) fn dictation_read_timed_out(&mut self) {
        if matches!(self.dictation.phase, Phase::Reading { .. }) {
            self.dictation.phase = Phase::Idle;
            self.presenter.notify(NO_FIELD);
        }
    }

    pub(super) fn dictation_field_read(&mut self) {
        let Phase::Reading { since, chord } =
            std::mem::replace(&mut self.dictation.phase, Phase::Idle)
        else {
            return;
        };
        let Some(field) = self.dictation.field.clone() else {
            self.presenter.notify(NO_FIELD);
            return;
        };
        if self.private_field(&field) {
            self.presenter.notify(PRIVATE_FIELD);
            return;
        }
        let recording = match self.dictation.input.begin() {
            Ok(recording) => recording,
            Err(error) => {
                self.notify_capture_error(error);
                return;
            }
        };
        let target = target_of(&field);
        self.dictation.phase = Phase::Listening {
            recording,
            since,
            target,
            chord,
            locked: false,
            open: false,
        };
        self.keyboard.set_listening(true);
        self.kill_timer(TIMER_DICTATE_IDLE);
        self.warm_speech();
        self.set_timer(TIMER_DICTATE, WATCH_MS);
        log("dictation listening");
    }

    pub(super) fn dictation_tick(&mut self) {
        match self.listening_step() {
            Step::Stop => self.kill_timer(TIMER_DICTATE),
            Step::Wait => {}
            Step::Opened => {
                let text = if self.dictation.is_locked() {
                    LISTENING_LOCKED
                } else {
                    LISTENING
                };
                self.overlay.listen(text, self.dictation.listening_target());
                self.dictation_tick();
            }
            Step::Locked => self
                .overlay
                .listen(LISTENING_LOCKED, self.dictation.listening_target()),
            Step::Finish => self.finish_listening(),
            Step::Abort(reason) => {
                self.abandon_dictation();
                self.presenter.notify(&reason);
            }
        }
    }

    fn listening_step(&mut self) -> Step {
        let microphone = self.dictation.input.is_microphone();
        let Phase::Listening {
            recording,
            since,
            chord,
            locked,
            open,
            ..
        } = &mut self.dictation.phase
        else {
            return Step::Stop;
        };
        if !*open {
            return match recording.opened() {
                Some(Ok(())) => {
                    *open = true;
                    Step::Opened
                }
                Some(Err(CaptureError::Denied)) => Step::Abort(MICROPHONE_BLOCKED.to_string()),
                Some(Err(CaptureError::Failed(reason))) => Step::Abort(reason),
                None if since.elapsed() >= OPEN_TIMEOUT => Step::Abort(MICROPHONE_SLOW.to_string()),
                None => Step::Wait,
            };
        }
        if recording.is_broken() {
            return Step::Abort(MICROPHONE_LOST.to_string());
        }
        let held = since.elapsed();
        let released = microphone && !key_down(chord.key);
        let full = held >= Duration::from_secs(MAX_SPEECH_SECONDS as u64);
        if full || !microphone || (released && !*locked && held >= SHORTEST_HOLD) {
            Step::Finish
        } else if released && !*locked {
            *locked = true;
            Step::Locked
        } else {
            Step::Wait
        }
    }

    fn warm_speech(&self) {
        if let Some(speech) = self.dictation.transcriber() {
            std::thread::spawn(move || speech.warm());
        }
    }

    fn arm_unload(&self) {
        let seconds = self.prefs.saved().idle_unload_secs;
        if seconds > 0 {
            let milliseconds = seconds.saturating_mul(1000).min(u64::from(u32::MAX));
            self.set_timer(TIMER_DICTATE_IDLE, milliseconds as u32);
        }
    }

    pub(super) fn dictation_idle(&mut self) {
        self.kill_timer(TIMER_DICTATE_IDLE);
        if self.dictation.is_busy() {
            self.arm_unload();
        } else if self
            .dictation
            .transcriber()
            .is_some_and(|speech| speech.unload())
        {
            log("speech model unloaded after idle");
        }
    }

    pub(super) fn abandon_dictation(&mut self) {
        self.kill_timer(TIMER_DICTATE);
        self.overlay.stop_listening();
        self.keyboard.set_listening(false);
        match std::mem::replace(&mut self.dictation.phase, Phase::Idle) {
            Phase::Listening { recording, .. } => recording.abandon(),
            Phase::Reading { .. } => {}
            other => self.dictation.phase = other,
        }
        self.arm_unload();
    }

    fn finish_listening(&mut self) {
        self.kill_timer(TIMER_DICTATE);
        self.keyboard.set_listening(false);
        let Phase::Listening {
            recording, target, ..
        } = std::mem::replace(&mut self.dictation.phase, Phase::Idle)
        else {
            return;
        };
        let Some(speech) = self.dictation.transcriber() else {
            recording.abandon();
            self.overlay.stop_listening();
            self.arm_unload();
            return;
        };
        self.dictation.job += 1;
        let job = self.dictation.job;
        self.overlay.listen(WRITING, target.placement);
        self.dictation.phase = Phase::Writing { job, target };
        let inbox = self.inbox.clone();
        std::thread::spawn(move || {
            let mut samples = recording.finish();
            log(&format!(
                "dictation heard {:.1} s",
                samples.len() as f64 / SPEECH_RATE as f64
            ));
            let result = speech.write(&mut samples);
            samples.fill(0.0);
            inbox.post(Inbound::Dictated(job, result));
        });
    }

    pub(super) fn dictation_done(&mut self, job: u64, result: Result<Spoken, String>) {
        let Phase::Writing {
            job: current,
            target,
        } = std::mem::replace(&mut self.dictation.phase, Phase::Idle)
        else {
            return;
        };
        if current != job {
            self.dictation.phase = Phase::Writing {
                job: current,
                target,
            };
            return;
        }
        self.overlay.stop_listening();
        self.arm_unload();
        if !self.prefs.saved().uses_dictation() {
            log("dictation was turned off while writing, so nothing was inserted");
            return;
        }
        let spoken = match result {
            Ok(spoken) => spoken,
            Err(reason) => {
                log(&format!("dictation failed: {reason}"));
                self.presenter.notify(WRITE_FAILED);
                return;
            }
        };
        let transcript = &spoken.transcript;
        log(&format!(
            "dictation wrote {} characters in {} ms (speech kept {:.1} s in {} ms, spectrogram {} ms, encoder {} ms, decoder {} ms, {} windows)",
            spoken.text.chars().count(),
            spoken.took.as_millis(),
            transcript.heard,
            transcript.trimming.as_millis(),
            transcript.spectrogram.as_millis(),
            transcript.encoder.as_millis(),
            transcript.decoder.as_millis(),
            transcript.windows
        ));
        if spoken.text.is_empty() {
            self.presenter.notify(NOTHING_HEARD);
            return;
        }
        if self.prefs.paused() || !self.prefs.saved().enabled {
            self.presenter.notify(PAUSED_WHILE_WRITING);
            return;
        }
        if !self.still_in(&target) {
            self.presenter.notify(FIELD_CHANGED);
            return;
        }
        self.effects.insert(inserted(&target, &spoken.text));
    }

    fn private_field(&self, field: &FieldSnapshot) -> bool {
        let app = Some(field.app.as_str()).filter(|app| !app.is_empty());
        is_redacted(self.prefs.saved(), app, field.is_password)
    }

    fn still_in(&self, target: &Target) -> bool {
        self.dictation.field.as_ref().is_some_and(|field| {
            field.field_id == target.field_id
                && field.app == target.app
                && !self.private_field(field)
        })
    }
}

fn load_voice(
    dir: &Path,
    cancel: &AtomicBool,
    post: &dyn Fn(VoiceEvent),
) -> Result<Arc<Speech>, String> {
    download_speech(dir, &|| cancel.load(Ordering::SeqCst), &|transfer| {
        post(VoiceEvent::Downloading(transfer))
    })
    .map_err(|failure| failure.message)?;
    post(VoiceEvent::Loading);
    Speech::loaded(dir).map(Arc::new)
}

impl From<Result<Arc<Speech>, String>> for VoiceEvent {
    fn from(loaded: Result<Arc<Speech>, String>) -> Self {
        match loaded {
            Ok(transcriber) => VoiceEvent::Ready(transcriber),
            Err(reason) => VoiceEvent::Failed(reason),
        }
    }
}
