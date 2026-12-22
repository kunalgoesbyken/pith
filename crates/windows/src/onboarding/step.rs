use pith_core::{DOWNLOADING_TITLE, RETRY_LABEL, Transfer};

const READY_DETAIL: &str = "Suggestions are ready to use.";
const CHECKING_HEADLINE: &str = "Checking the download";
const DONE_LABEL: &str = "Done";
const RETRY_HINT: &str = "Press Retry, or use a model file you already have. If it keeps failing, check your internet, a company network or proxy, and free disk space.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Preparing,
    Downloading(Transfer),
    Loading,
    Practice,
    Failed(String),
    Finished,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Progress(Transfer),
    Loading,
    Ready,
    Failed(String),
    Retry,
    ChooseFile,
    Done,
    Close,
}

impl Step {
    pub fn next(self, event: Event) -> Step {
        match (self, event) {
            (step @ (Step::Finished | Step::Closed), _) => step,
            (_, Event::Close) => Step::Closed,
            (Step::Practice, Event::Done) => Step::Finished,
            (Step::Failed(_), Event::Done) => Step::Closed,
            (Step::Failed(_), Event::Retry) => Step::Preparing,
            (step @ Step::Practice, _) => step,
            (_, Event::Ready) => Step::Practice,
            (_, Event::Failed(error)) => Step::Failed(error),
            (_, Event::Progress(transfer)) => Step::Downloading(transfer),
            (Step::Preparing | Step::Downloading(_) | Step::Failed(_), Event::Loading) => {
                Step::Loading
            }
            (step, _) => step,
        }
    }

    pub fn is_over(&self) -> bool {
        matches!(self, Step::Finished | Step::Closed)
    }

    pub fn status(&self) -> String {
        match self {
            Step::Preparing => "Starting Pith".to_string(),
            Step::Downloading(transfer) => format!("{}: {}", self.headline(), transfer.describe()),
            Step::Loading => "Loading the model".to_string(),
            Step::Practice | Step::Finished | Step::Closed => "Model ready".to_string(),
            Step::Failed(error) => format!("Pith could not start: {error}"),
        }
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Step::Failed(_))
    }

    pub fn detail(&self) -> Option<String> {
        match self {
            Step::Downloading(transfer) => Some(transfer.describe()),
            Step::Practice | Step::Finished | Step::Closed => Some(READY_DETAIL.to_string()),
            Step::Failed(_) => Some(RETRY_HINT.to_string()),
            Step::Preparing | Step::Loading => None,
        }
    }

    pub fn headline(&self) -> String {
        match self {
            Step::Preparing => "Starting Pith".to_string(),
            Step::Downloading(transfer) if transfer.is_complete() => CHECKING_HEADLINE.to_string(),
            Step::Downloading(_) => DOWNLOADING_TITLE.to_string(),
            Step::Loading => "Loading the model".to_string(),
            Step::Practice | Step::Finished | Step::Closed => "Ready".to_string(),
            Step::Failed(_) => self.status(),
        }
    }

    pub fn permille(&self) -> Option<u32> {
        match self {
            Step::Downloading(transfer) => Some(transfer.permille()),
            _ => None,
        }
    }

    pub fn action_label(&self) -> &'static str {
        if self.is_failed() {
            RETRY_LABEL
        } else {
            DONE_LABEL
        }
    }

    pub fn offers_file(&self) -> bool {
        self.is_failed()
    }

    pub fn practice_enabled(&self) -> bool {
        matches!(self, Step::Practice)
    }

    pub fn done_enabled(&self) -> bool {
        matches!(self, Step::Practice | Step::Failed(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn downloading(done: u64, total: u64) -> Step {
        Step::Downloading(Transfer::new(done, total))
    }

    fn progress(done: u64, total: u64) -> Event {
        Event::Progress(Transfer::new(done, total))
    }

    fn failed(message: &str) -> Step {
        Step::Failed(message.into())
    }

    #[test]
    fn events_move_the_flow_forward_and_late_ones_are_ignored() {
        let rows = [
            (Step::Preparing, progress(0, 397), downloading(0, 397)),
            (
                downloading(0, 397),
                progress(100, 397),
                downloading(100, 397),
            ),
            (downloading(100, 397), Event::Loading, Step::Loading),
            (
                downloading(397, 397),
                progress(397, 397),
                downloading(397, 397),
            ),
            (downloading(397, 397), Event::Loading, Step::Loading),
            (Step::Loading, Event::Loading, Step::Loading),
            (Step::Loading, Event::Ready, Step::Practice),
            (Step::Practice, Event::Done, Step::Finished),
            (Step::Preparing, Event::Loading, Step::Loading),
            (Step::Preparing, Event::Ready, Step::Practice),
            (Step::Preparing, progress(0, 0), downloading(0, 0)),
            (Step::Preparing, progress(9, 5), downloading(5, 5)),
            (Step::Preparing, Event::Done, Step::Preparing),
            (downloading(1, 2), Event::Done, downloading(1, 2)),
            (Step::Loading, Event::Done, Step::Loading),
            (Step::Practice, progress(1, 2), Step::Practice),
            (Step::Practice, Event::Loading, Step::Practice),
            (Step::Practice, Event::Failed("late".into()), Step::Practice),
            (
                Step::Preparing,
                Event::Failed("offline".into()),
                failed("offline"),
            ),
            (failed("offline"), Event::Ready, Step::Practice),
            (failed("offline"), progress(1, 2), downloading(1, 2)),
            (failed("offline"), Event::Loading, Step::Loading),
            (
                failed("offline"),
                Event::Failed("again".into()),
                failed("again"),
            ),
            (failed("x"), Event::Done, Step::Closed),
            (failed("offline"), Event::Retry, Step::Preparing),
            (Step::Preparing, Event::Retry, Step::Preparing),
            (downloading(1, 2), Event::Retry, downloading(1, 2)),
            (Step::Practice, Event::Retry, Step::Practice),
        ];
        for row in rows {
            let (step, event, expected) = row.clone();
            assert_eq!(step.next(event), expected, "{row:?}");
        }
    }

    #[test]
    fn closing_works_from_every_live_step_and_the_ends_are_terminal() {
        for step in [
            Step::Preparing,
            downloading(1, 2),
            Step::Loading,
            Step::Practice,
            failed("x"),
        ] {
            assert_eq!(step.clone().next(Event::Close), Step::Closed, "{step:?}");
        }
        for end in [Step::Finished, Step::Closed] {
            for event in [
                Event::Ready,
                Event::Done,
                Event::Loading,
                Event::Close,
                Event::Retry,
                progress(1, 2),
                Event::Failed("x".into()),
            ] {
                assert_eq!(end.clone().next(event.clone()), end, "{end:?} {event:?}");
            }
        }
    }

    #[test]
    fn status_reports_size_and_time_left_and_gates_controls() {
        let transfer = Transfer {
            done: 120_000_000,
            total: 271_000_000,
            bytes_per_second: Some(3_800_000),
        };
        let downloading = Step::Downloading(transfer);
        assert_eq!(
            downloading.status(),
            "Downloading the model: 120 of 271 MB, about 40 s left"
        );
        assert_eq!(downloading.headline(), "Downloading the model");
        assert_eq!(
            downloading.detail().as_deref(),
            Some("120 of 271 MB, about 40 s left")
        );
        assert_eq!(downloading.permille(), Some(442));
        assert!(!downloading.practice_enabled() && !downloading.done_enabled());
        assert_eq!(Step::Practice.status(), "Model ready");
        assert!(Step::Practice.practice_enabled() && Step::Practice.done_enabled());
        let failed = Step::Failed("offline".into());
        assert_eq!(failed.status(), "Pith could not start: offline");
        assert!(!failed.practice_enabled() && failed.done_enabled());
        assert!(failed.detail().is_some_and(|hint| hint.contains("Retry")));
    }

    #[test]
    fn a_full_download_reads_as_checking_until_the_model_starts_loading() {
        let full = downloading(397_000_000, 397_000_000);
        assert_eq!(full.headline(), "Checking the download");
        assert_eq!(full.permille(), Some(1000));
        assert_eq!(
            downloading(1, 397_000_000).headline(),
            "Downloading the model"
        );
        assert_eq!(downloading(0, 0).headline(), "Downloading the model");
    }

    #[test]
    fn only_a_failed_start_offers_retry() {
        assert_eq!(failed("x").action_label(), "Retry");
        for step in [
            Step::Preparing,
            downloading(1, 2),
            Step::Loading,
            Step::Practice,
        ] {
            assert_eq!(step.action_label(), "Done", "{step:?}");
        }
    }

    #[test]
    fn permille_never_overflows_and_a_zero_total_reads_as_zero() {
        let rows = [
            (downloading(0, 0), Some(0)),
            (downloading(u64::MAX - 1, u64::MAX), Some(999)),
        ];
        for row in rows {
            let (step, permille) = row.clone();
            assert_eq!(step.permille(), permille, "{row:?}");
        }
    }
}
