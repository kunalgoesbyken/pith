mod fcitx;
mod ibus;

use std::time::{Duration, Instant};

use fcitx::Fcitx;
use ibus::IBus;

const REUSE: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Backoff(Option<Instant>);

impl Backoff {
    fn open(&self) -> bool {
        self.0.is_none_or(|until| Instant::now() >= until)
    }

    fn later(&mut self) {
        self.0 = Some(Instant::now() + RETRY);
    }
}

#[derive(Default)]
pub(crate) struct InputMethod {
    ibus: IBus,
    fcitx: Fcitx,
    last: Option<(Instant, bool)>,
}

impl InputMethod {
    pub(crate) async fn composes(&mut self, fresh: bool) -> bool {
        if !fresh
            && let Some((at, answer)) = self.last
            && at.elapsed() < REUSE
        {
            return answer;
        }
        let answer = self.ibus.composes().await || self.fcitx.composes().await;
        self.last = Some((Instant::now(), answer));
        answer
    }
}
