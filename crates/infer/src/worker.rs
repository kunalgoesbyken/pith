use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pith_core::{Completer, Completion, CompletionRequest, Config, InferenceRuntime};

use crate::Failure;
use crate::remote::RemoteCompleter;

pub enum Backend {
    Local {
        model_path: PathBuf,
        threads: usize,
        runtime: InferenceRuntime,
        context_tokens: u32,
        idle_unload_secs: u64,
    },
    Remote {
        url: String,
        model: Option<String>,
    },
}

pub type DoneCallback = Box<dyn Fn(u64, Result<Completion, String>) + Send>;
pub type ReadyCallback = Box<dyn Fn(Result<Ready, Failure>) + Send>;
pub type Prepare = Box<dyn Fn(&Config, &dyn Fn() -> bool) -> Result<Backend, Failure> + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    Loaded,
    Unloaded,
}

#[derive(Debug)]
pub struct Ready {
    pub name: String,
    pub local_runtime: Option<InferenceRuntime>,
    pub phase: Phase,
}

const RETRY_AFTER: Duration = Duration::from_secs(30);

pub struct Worker {
    jobs: Sender<Message>,
    latest: Arc<AtomicU64>,
    reloads: Arc<AtomicU64>,
    gate: Arc<Gate>,
    exited: Receiver<()>,
}

impl Worker {
    pub fn spawn(
        config: Config,
        prepare: Prepare,
        on_ready: ReadyCallback,
        on_done: DoneCallback,
    ) -> Self {
        let (jobs, rx) = channel();
        let latest = Arc::new(AtomicU64::new(0));
        let reloads = Arc::new(AtomicU64::new(0));
        let gate = Arc::new(Gate::default());
        let signals = Signals {
            latest: latest.clone(),
            reloads: reloads.clone(),
            gate: gate.clone(),
        };
        let (alive, exited) = channel::<()>();
        std::thread::Builder::new()
            .name("pith-infer".into())
            .spawn(move || {
                let _alive = alive;
                work(config, prepare, rx, signals, on_ready, on_done)
            })
            .expect("spawn inference thread");
        Self {
            jobs,
            latest,
            reloads,
            gate,
            exited,
        }
    }

    pub fn submit(&self, generation: u64, request: CompletionRequest) {
        self.latest.store(generation, Ordering::SeqCst);
        self.send(Job::Complete(generation, request));
    }

    pub fn warm(&self, request: CompletionRequest) {
        self.send(Job::Warm(request));
    }

    fn send(&self, job: Job) {
        let mut parking = self.gate.held();
        if !parking.loading {
            let _ = self.jobs.send(Message::Job(job));
            return;
        }
        let latest = self.latest.load(Ordering::SeqCst);
        parking.parked = Some(match parking.parked.take() {
            Some(held) => held.or_newer(job, latest),
            None => job,
        });
    }

    pub fn reload(&self, config: Config) {
        self.latest.store(0, Ordering::SeqCst);
        let epoch = self.reloads.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.jobs.send(Message::Reload(Reload {
            config: Box::new(config),
            epoch,
        }));
    }

    pub fn unload(&self) {
        let _ = self.jobs.send(Message::Unload);
    }

    pub fn cancel(&self) {
        self.latest.store(0, Ordering::SeqCst);
    }

    pub fn shutdown(self, wait: Duration) -> bool {
        self.latest.store(0, Ordering::SeqCst);
        self.reloads.fetch_add(1, Ordering::SeqCst);
        drop(self.jobs);
        matches!(
            self.exited.recv_timeout(wait),
            Err(RecvTimeoutError::Disconnected)
        )
    }
}

enum Job {
    Complete(u64, CompletionRequest),
    Warm(CompletionRequest),
}

impl Job {
    fn or_newer(self, newer: Self, latest: u64) -> Self {
        match (self, newer) {
            (complete @ Self::Complete(generation, _), Self::Warm(_)) if generation == latest => {
                complete
            }
            (_, newer) => newer,
        }
    }
}

struct Parking {
    loading: bool,
    parked: Option<Job>,
}

struct Gate(Mutex<Parking>);

impl Default for Gate {
    fn default() -> Self {
        Self(Mutex::new(Parking {
            loading: true,
            parked: None,
        }))
    }
}

impl Gate {
    fn held(&self) -> MutexGuard<'_, Parking> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        self.held().loading = true;
    }

    fn open(&self, pending: &mut Option<Job>, latest: &AtomicU64) {
        let mut parking = self.held();
        parking.loading = false;
        if let Some(parked) = parking.parked.take() {
            let latest = latest.load(Ordering::SeqCst);
            *pending = Some(match pending.take() {
                Some(held) => held.or_newer(parked, latest),
                None => parked,
            });
        }
    }
}

struct Reload {
    config: Box<Config>,
    epoch: u64,
}

enum Message {
    Job(Job),
    Unload,
    Reload(Reload),
}

struct Signals {
    latest: Arc<AtomicU64>,
    reloads: Arc<AtomicU64>,
    gate: Arc<Gate>,
}

enum Exit {
    Unload,
    Closed,
    Reload(Reload),
}

impl Exit {
    fn reload(self) -> Option<Reload> {
        match self {
            Self::Reload(reload) => Some(reload),
            Self::Unload | Self::Closed => None,
        }
    }
}

fn next_job(rx: &Receiver<Message>) -> Result<Job, Exit> {
    loop {
        match rx.recv() {
            Ok(Message::Job(job)) => return Ok(job),
            Ok(Message::Unload) => {}
            Ok(Message::Reload(reload)) => return Err(Exit::Reload(reload)),
            Err(_) => return Err(Exit::Closed),
        }
    }
}

fn serve(
    completer: &mut dyn Completer,
    rx: &Receiver<Message>,
    latest: &AtomicU64,
    on_done: &dyn Fn(u64, Result<Completion, String>),
    idle: Option<Duration>,
    mut pending: Option<Job>,
) -> Exit {
    loop {
        let mut job = match pending.take() {
            Some(job) => job,
            None => {
                let message = match idle {
                    Some(limit) => match rx.recv_timeout(limit) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => return Exit::Unload,
                        Err(RecvTimeoutError::Disconnected) => return Exit::Closed,
                    },
                    None => match rx.recv() {
                        Ok(message) => message,
                        Err(_) => return Exit::Closed,
                    },
                };
                match message {
                    Message::Job(job) => job,
                    Message::Unload => return Exit::Unload,
                    Message::Reload(reload) => return Exit::Reload(reload),
                }
            }
        };
        let mut unload = false;
        while let Ok(newer) = rx.try_recv() {
            match newer {
                Message::Job(newer) => job = job.or_newer(newer, latest.load(Ordering::SeqCst)),
                Message::Unload => unload = true,
                Message::Reload(reload) => return Exit::Reload(reload),
            }
        }
        match job {
            Job::Complete(generation, request) if latest.load(Ordering::SeqCst) == generation => {
                let cancelled = || latest.load(Ordering::SeqCst) != generation;
                let result = completer.complete(&request, &cancelled);
                if !cancelled() {
                    on_done(generation, result);
                }
            }
            Job::Complete(..) => {}
            Job::Warm(request) => {
                let at = latest.load(Ordering::SeqCst);
                completer.warm(&request, &|| latest.load(Ordering::SeqCst) != at);
            }
        }
        if unload {
            return Exit::Unload;
        }
    }
}

fn retry_due(retry_automatically: bool, since_failure: Duration) -> bool {
    retry_automatically && since_failure >= RETRY_AFTER
}

fn work(
    config: Config,
    prepare: Prepare,
    rx: Receiver<Message>,
    signals: Signals,
    on_ready: ReadyCallback,
    on_done: DoneCallback,
) {
    let mut active = Reload {
        config: Box::new(config),
        epoch: 0,
    };
    let mut pending = None;
    loop {
        let superseded = || signals.reloads.load(Ordering::SeqCst) != active.epoch;
        let mut retry_automatically = true;
        signals.gate.close();
        let outcome = prepare(&active.config, &superseded)
            .and_then(|backend| run(backend, &rx, &signals, &on_ready, &on_done, &mut pending));
        match outcome {
            Ok(None) => return,
            Ok(Some(reload)) => {
                active = reload;
                continue;
            }
            Err(failure) if !superseded() => {
                retry_automatically = failure.retry_automatically;
                signals.gate.open(&mut pending, &signals.latest);
                on_ready(Err(failure));
            }
            Err(_) => signals.gate.open(&mut pending, &signals.latest),
        }
        let failed_at = Instant::now();
        loop {
            match next_job(&rx) {
                Ok(job) if retry_due(retry_automatically, failed_at.elapsed()) => {
                    pending = Some(job);
                    break;
                }
                Ok(_) => {}
                Err(Exit::Reload(reload)) => {
                    active = reload;
                    break;
                }
                Err(_) => return,
            }
        }
    }
}

fn run(
    backend: Backend,
    rx: &Receiver<Message>,
    signals: &Signals,
    on_ready: &ReadyCallback,
    on_done: &DoneCallback,
    pending: &mut Option<Job>,
) -> Result<Option<Reload>, Failure> {
    match backend {
        Backend::Remote { url, model } => {
            signals.gate.open(pending, &signals.latest);
            let remote_ready = || {
                on_ready(Ok(Ready {
                    name: "remote server".into(),
                    local_runtime: None,
                    phase: Phase::Loaded,
                }))
            };
            remote_ready();
            let failing = AtomicBool::new(false);
            let watched = |generation: u64, result: Result<Completion, String>| {
                match &result {
                    Err(error) if !failing.swap(true, Ordering::SeqCst) => {
                        on_ready(Err(Failure::download(format!(
                            "Could not get a suggestion from the server: {error}"
                        ))));
                    }
                    Ok(_) if failing.swap(false, Ordering::SeqCst) => remote_ready(),
                    _ => {}
                }
                on_done(generation, result);
            };
            let mut completer = RemoteCompleter::new(&url, model);
            loop {
                match serve(
                    &mut completer,
                    rx,
                    &signals.latest,
                    &watched,
                    None,
                    pending.take(),
                ) {
                    Exit::Unload => {}
                    exit => return Ok(exit.reload()),
                }
            }
        }
        #[cfg(feature = "llama")]
        Backend::Local {
            model_path,
            threads,
            runtime,
            context_tokens,
            idle_unload_secs,
        } => {
            let name = model_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let idle = (idle_unload_secs > 0).then(|| Duration::from_secs(idle_unload_secs));
            let mut active_runtime = runtime;
            let mut reloading = false;
            loop {
                signals.gate.close();
                if reloading {
                    on_ready(Ok(Ready {
                        name: name.clone(),
                        local_runtime: None,
                        phase: Phase::Loading,
                    }));
                }
                let mut serve_local = |active| -> Result<Exit, String> {
                    let handle = crate::LlamaModelHandle::load_with_runtime(&model_path, active)?;
                    let mut session = handle.session(threads, context_tokens)?;
                    let runtime_name = match active {
                        InferenceRuntime::Cpu if runtime == InferenceRuntime::Gpu => "CPU fallback",
                        InferenceRuntime::Cpu => "CPU",
                        InferenceRuntime::Gpu => "GPU",
                    };
                    signals.gate.open(pending, &signals.latest);
                    on_ready(Ok(Ready {
                        name: format!("{name}, {runtime_name}"),
                        local_runtime: Some(active),
                        phase: Phase::Loaded,
                    }));
                    Ok(serve(
                        &mut session,
                        rx,
                        &signals.latest,
                        on_done,
                        idle,
                        pending.take(),
                    ))
                };
                let outcome = match serve_local(active_runtime) {
                    Err(gpu_error) if active_runtime == InferenceRuntime::Gpu => {
                        pith_core::log(&format!(
                            "GPU inference could not start: {gpu_error}; trying CPU"
                        ));
                        active_runtime = InferenceRuntime::Cpu;
                        serve_local(active_runtime)
                            .map_err(|cpu_error| format!("GPU: {gpu_error}. CPU: {cpu_error}"))
                    }
                    result => result,
                };
                let exit = outcome
                    .inspect_err(|error| crate::resolve::note_load_failure(&model_path, error))?;
                match exit {
                    Exit::Unload => {}
                    exit => return Ok(exit.reload()),
                }
                on_ready(Ok(Ready {
                    name: format!("{name}, unloaded"),
                    local_runtime: None,
                    phase: Phase::Unloaded,
                }));
                match next_job(rx) {
                    Ok(job) => {
                        *pending = Some(job);
                        reloading = true;
                    }
                    Err(exit) => return Ok(exit.reload()),
                }
            }
        }
        #[cfg(not(feature = "llama"))]
        Backend::Local { .. } => Err(Failure::once("built without local inference")),
    }
}

#[cfg(target_arch = "x86_64")]
fn compiled_for() -> [(&'static str, bool, bool); 5] {
    let on = |flag: Option<&str>| flag != Some("OFF");
    [
        (
            "AVX",
            on(option_env!("GGML_AVX")),
            std::arch::is_x86_feature_detected!("avx"),
        ),
        (
            "AVX2",
            on(option_env!("GGML_AVX2")),
            std::arch::is_x86_feature_detected!("avx2"),
        ),
        (
            "FMA",
            on(option_env!("GGML_FMA")),
            std::arch::is_x86_feature_detected!("fma"),
        ),
        (
            "F16C",
            on(option_env!("GGML_F16C")),
            std::arch::is_x86_feature_detected!("f16c"),
        ),
        (
            "BMI2",
            on(option_env!("GGML_BMI2")),
            std::arch::is_x86_feature_detected!("bmi2"),
        ),
    ]
}

#[cfg(target_arch = "x86_64")]
pub fn cpu_supported() -> Result<(), String> {
    let missing: Vec<&str> = compiled_for()
        .into_iter()
        .filter(|(_, needed, present)| *needed && !present)
        .map(|(name, _, _)| name)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing.join("/"))
    }
}

#[cfg(target_arch = "x86_64")]
pub fn avx_build_would_run() -> bool {
    let features = compiled_for();
    let lacks_extras = features
        .iter()
        .any(|(name, needed, present)| *name != "AVX" && *needed && !*present);
    lacks_extras && features[0].2
}

#[cfg(not(target_arch = "x86_64"))]
pub fn avx_build_would_run() -> bool {
    false
}

#[cfg(not(target_arch = "x86_64"))]
pub fn cpu_supported() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(prepare: Prepare) -> Worker {
        Worker::spawn(
            Config::default(),
            prepare,
            Box::new(|_| {}),
            Box::new(|_, _| {}),
        )
    }

    struct Echo;

    impl Completer for Echo {
        fn complete(
            &mut self,
            request: &CompletionRequest,
            _cancelled: &dyn Fn() -> bool,
        ) -> Result<Completion, String> {
            Ok(Completion {
                text: request.prompt.clone(),
                mean_logprob: None,
                first_word_logprob: None,
                tokens: 1,
                prompt_tokens_evaluated: 0,
                stop: pith_core::StopReason::EndOfText,
            })
        }
    }

    fn request(prompt: &str) -> CompletionRequest {
        CompletionRequest {
            field_id: 1,
            prompt: prompt.into(),
            forced_prefix: String::new(),
            max_tokens: 1,
            max_words: 1,
            max_sentences: 1,
            max_line_breaks: 0,
            min_continue_logprob: 0.0,
        }
    }

    fn serve_all(messages: Vec<Message>, done: &Arc<std::sync::Mutex<Vec<String>>>) -> Exit {
        let (tx, rx) = channel();
        for message in messages {
            tx.send(message).unwrap();
        }
        let sink = done.clone();
        let on_done: DoneCallback = Box::new(move |_, result| {
            sink.lock().unwrap().push(result.unwrap().text);
        });
        drop(tx);
        let latest = AtomicU64::new(1);
        serve(&mut Echo, &rx, &latest, &on_done, None, None)
    }

    #[test]
    fn an_unload_request_finishes_the_latest_job_before_ending_the_session() {
        let done = Arc::default();
        let exit = serve_all(
            vec![
                Message::Job(Job::Complete(1, request("a"))),
                Message::Unload,
                Message::Job(Job::Complete(1, request("b"))),
            ],
            &done,
        );
        assert!(matches!(exit, Exit::Unload));
        assert_eq!(*done.lock().unwrap(), ["b"]);
    }

    #[test]
    fn a_closed_queue_still_ends_the_session_as_closed() {
        let done = Arc::default();
        let exit = serve_all(vec![Message::Job(Job::Complete(1, request("a")))], &done);
        assert!(matches!(exit, Exit::Closed));
        assert_eq!(*done.lock().unwrap(), ["a"]);
    }

    #[test]
    fn waiting_for_work_skips_unload_requests() {
        let (tx, rx) = channel();
        tx.send(Message::Unload).unwrap();
        tx.send(Message::Job(Job::Complete(7, request("x"))))
            .unwrap();
        assert_eq!(
            next_job(&rx).ok().and_then(|job| match job {
                Job::Complete(generation, _) => Some(generation),
                Job::Warm(_) => None,
            }),
            Some(7)
        );
        drop(tx);
        assert!(matches!(next_job(&rx), Err(Exit::Closed)));
    }

    #[test]
    fn only_a_failure_that_may_repeat_is_retried_by_itself_and_only_after_the_wait() {
        let rows = [
            (true, RETRY_AFTER, true),
            (true, RETRY_AFTER - Duration::from_millis(1), false),
            (false, RETRY_AFTER, false),
            (false, Duration::MAX, false),
        ];
        for (automatic, waited, due) in rows {
            assert_eq!(retry_due(automatic, waited), due, "{automatic} {waited:?}");
        }
    }

    #[test]
    fn shutdown_reports_whether_the_thread_let_go_within_the_wait() {
        let rows = [
            (Duration::ZERO, Duration::from_secs(5), true),
            (Duration::from_millis(400), Duration::from_millis(20), false),
        ];
        for row in rows {
            let (delay, wait, released) = row;
            let worker = worker(Box::new(move |_, _| {
                std::thread::sleep(delay);
                Err("no model".into())
            }));
            assert_eq!(worker.shutdown(wait), released, "{row:?}");
        }
    }

    const DOWNLOAD_LIMIT: Duration = Duration::from_secs(3);

    fn download_that_watches(started: Sender<()>, seen: Sender<bool>) -> Prepare {
        let calls = Arc::new(AtomicU64::new(0));
        Box::new(move |_, superseded| {
            if calls.fetch_add(1, Ordering::SeqCst) > 0 {
                return Err("no model".into());
            }
            let _ = started.send(());
            let until = Instant::now() + DOWNLOAD_LIMIT;
            while !superseded() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = seen.send(superseded());
            Err(Failure::once("download cancelled"))
        })
    }

    #[test]
    fn picking_another_model_cancels_the_download_that_is_running() {
        let (started, running) = channel();
        let (seen, outcome) = channel();
        let worker = worker(download_that_watches(started, seen));
        running.recv_timeout(DOWNLOAD_LIMIT).unwrap();
        worker.reload(Config::default());
        assert_eq!(outcome.recv_timeout(DOWNLOAD_LIMIT), Ok(true));
        assert!(worker.shutdown(DOWNLOAD_LIMIT));
    }

    #[test]
    fn erasing_the_data_cancels_the_download_that_is_running_before_the_files_go() {
        let (started, running) = channel();
        let (seen, outcome) = channel();
        let worker = worker(download_that_watches(started, seen));
        running.recv_timeout(DOWNLOAD_LIMIT).unwrap();
        assert!(worker.shutdown(DOWNLOAD_LIMIT));
        assert_eq!(outcome.recv_timeout(DOWNLOAD_LIMIT), Ok(true));
    }

    #[test]
    fn a_download_that_nobody_cancelled_is_not_reported_as_cancelled() {
        let (started, running) = channel();
        let (seen, outcome) = channel();
        let worker = worker(download_that_watches(started, seen));
        running.recv_timeout(DOWNLOAD_LIMIT).unwrap();
        worker.cancel();
        worker.unload();
        assert_eq!(outcome.recv_timeout(DOWNLOAD_LIMIT * 2), Ok(false));
        assert!(worker.shutdown(DOWNLOAD_LIMIT));
    }
}
