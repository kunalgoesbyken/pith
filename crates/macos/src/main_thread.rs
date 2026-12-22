use std::sync::mpsc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;

pub(crate) fn later(job: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(marker) = MainThreadMarker::new() {
            job(marker);
        }
    });
}

pub(crate) fn call<T: Send + 'static>(
    wait: Duration,
    job: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if MainThreadMarker::new().is_some() {
        return Some(job());
    }
    let (sender, receiver) = mpsc::channel();
    later(move |_| {
        let _ = sender.send(job());
    });
    receiver.recv_timeout(wait).ok()
}
