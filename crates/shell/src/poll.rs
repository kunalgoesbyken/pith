use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pith_core::{Config, Rect};

use crate::fault::Fault;
use crate::field::{Fields, InsertError, Inserted, Reading, Report, Target};
use crate::focus::{Focused, is_readable, read_focused};

const ACTIVE_POLL: Duration = Duration::from_millis(40);
const IDLE_POLL: Duration = Duration::from_millis(200);
const DORMANT_POLL: Duration = Duration::from_secs(1);
const ACTIVE_FOR: Duration = Duration::from_millis(1500);
const DORMANT_AFTER: Duration = Duration::from_secs(30);
const JOIN_LIMIT: Duration = Duration::from_secs(2);
const NO_PRESS: u64 = 0;

pub enum Command {
    Read(u64),
    Insert(String, Target),
    Config(Box<Config>),
}

impl Command {
    pub fn refresh() -> Self {
        Self::Read(NO_PRESS)
    }

    pub fn config(config: &Config) -> Self {
        Self::Config(Box::new(config.clone()))
    }
}

pub trait Accessibility {
    type Focus: Focused;

    fn focused(&mut self) -> Option<Self::Focus>;
    fn prepare(&mut self, _field: &Self::Focus) {}
    fn works(&mut self) -> Vec<Rect>;
    fn insert(&mut self, text: &str, target: &Target) -> Result<Inserted, InsertError>;
}

pub struct PollingFields {
    read_ms: Arc<AtomicU64>,
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
    finished: Receiver<()>,
}

#[derive(Default)]
pub struct Pending {
    pub config: Option<Config>,
    pub forced: bool,
    pub served: Option<u64>,
    pub inserts: Vec<(String, Target)>,
}

impl Pending {
    pub fn command(&mut self, command: Command) {
        match command {
            Command::Read(id) => {
                self.forced = true;
                self.served = Some(self.served.map_or(id, |served| served.max(id)));
            }
            Command::Insert(text, target) => self.inserts.push((text, target)),
            Command::Config(config) => self.config = Some(*config),
        }
    }
}

fn serve<A: Accessibility>(
    mut accessibility: A,
    mut config: Config,
    own_pid: u32,
    commands: Receiver<Command>,
    read_ms: &AtomicU64,
    on_report: impl Fn(Result<Report, Fault>),
) {
    let mut last: Option<Reading> = None;
    let mut active_until = Instant::now();
    let mut disconnected = false;
    while !disconnected {
        let now = Instant::now();
        let interval = if now < active_until {
            ACTIVE_POLL
        } else if now < active_until + DORMANT_AFTER {
            IDLE_POLL
        } else {
            DORMANT_POLL
        };
        let mut pending = Pending::default();
        match commands.recv_timeout(interval) {
            Ok(command) => pending.command(command),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        loop {
            match commands.try_recv() {
                Ok(command) => pending.command(command),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if let Some(updated) = pending.config.take() {
            config = updated;
        }
        for (text, target) in pending.inserts.drain(..) {
            on_report(Ok(Report::Inserted(accessibility.insert(&text, &target))));
            pending.forced = true;
            active_until = Instant::now() + ACTIVE_FOR;
        }
        let started = Instant::now();
        let reading = match accessibility.focused() {
            Some(field) => {
                if is_readable(&field, &config) {
                    accessibility.prepare(&field);
                }
                let works = accessibility.works();
                read_focused(&field, &config, &works, own_pid)
            }
            None => Reading::Nothing,
        };
        read_ms.store(
            u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
        let changed = last.as_ref() != Some(&reading);
        if changed || pending.forced || pending.served.is_some() {
            if changed {
                active_until = Instant::now() + ACTIVE_FOR;
            }
            on_report(Ok(Report::Reading(reading.clone(), pending.served)));
            last = Some(reading);
        }
    }
}

impl PollingFields {
    pub fn spawn<A: Accessibility>(
        make: impl FnOnce() -> A + Send + 'static,
        config: Config,
        own_pid: u32,
        on_report: impl Fn(Result<Report, Fault>) + Send + 'static,
    ) -> Result<Self, Fault> {
        let (commands, received) = channel();
        let (done, finished) = channel();
        let read_ms = Arc::new(AtomicU64::new(0));
        let timing = read_ms.clone();
        let thread = std::thread::Builder::new()
            .name("pith-reader".into())
            .spawn(move || {
                serve(make(), config, own_pid, received, &timing, on_report);
                let _ = done.send(());
            })
            .map_err(|error| Fault::new(format!("reader thread: {error}")))?;
        Ok(Self {
            read_ms,
            commands,
            thread: Some(thread),
            finished,
        })
    }
}

impl Fields for PollingFields {
    fn request(&self, id: u64) {
        let _ = self.commands.send(Command::Read(id));
    }

    fn refresh(&self) {
        let _ = self.commands.send(Command::refresh());
    }

    fn insert(&self, text: String, target: Target) {
        let _ = self.commands.send(Command::Insert(text, target));
    }

    fn set_config(&self, config: &Config) {
        let _ = self.commands.send(Command::config(config));
    }

    fn read_ms(&self) -> u64 {
        self.read_ms.load(Ordering::Relaxed)
    }
}

impl Drop for PollingFields {
    fn drop(&mut self) {
        let (closed, _) = channel();
        self.commands = closed;
        if let Some(thread) = self.thread.take()
            && !matches!(
                self.finished.recv_timeout(JOIN_LIMIT),
                Err(RecvTimeoutError::Timeout)
            )
        {
            let _ = thread.join();
        }
    }
}
