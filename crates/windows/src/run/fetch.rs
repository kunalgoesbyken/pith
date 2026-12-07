use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);

#[derive(Default)]
pub struct Fetch {
    epoch: u64,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Fetch {
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn start(&mut self, work: impl FnOnce(u64, &AtomicBool) + Send + 'static) {
        self.cancel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::clone(&cancel);
        let epoch = self.epoch;
        let previous = self.thread.take();
        self.thread = Some(std::thread::spawn(move || {
            if let Some(previous) = previous {
                let _ = previous.join();
            }
            work(epoch, &cancel);
        }));
    }

    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.epoch += 1;
    }

    pub fn finish_by(&mut self, deadline: Instant) {
        while Instant::now() < deadline && self.thread.as_ref().is_some_and(|t| !t.is_finished()) {
            std::thread::sleep(POLL);
        }
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}
