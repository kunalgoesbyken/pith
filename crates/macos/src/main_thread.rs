use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;

pub(crate) fn later(job: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(marker) = MainThreadMarker::new() {
            job(marker);
        }
    });
}
