use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pith_core::{
    Chord, Completion, CompletionRequest, Config, Drawn, FieldSnapshot, ModelPreset, Placement,
    Rect, Registrar, StopReason, TextStyle,
};
use pith_shell::{
    Capture, Current, Fault, Fields, Held, Host, Inbound, Inbox, Inference, Inserted, KeyCapture,
    Options, Ports, Presenter, Reading, Report, Stroke, Target, Verdict,
};

const COMPLETION: &str = "world";
const WAIT: Duration = Duration::from_secs(10);
const KEY_WAIT_FLOOR: Duration = Duration::from_millis(390);
const KEY_WAIT_LIMIT: Duration = Duration::from_millis(990);
const SLOW_READ: Duration = Duration::from_millis(300);
const MEASURED_READ_MS: u64 = 500;
const SLOWER_READ: Duration = Duration::from_millis(800);
const TOO_SLOW_READ: Duration = Duration::from_millis(1300);
const LATE: Duration = Duration::from_millis(500);
const FIRST_BINDING: i32 = 1;
const BOX: Rect = Rect {
    x: 0,
    y: 0,
    width: 300,
    height: 40,
};

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Shown(Vec<String>, Option<Rect>),
    Hidden,
    Registered(i32, Chord),
    Unregistered(i32),
    Requested(u64),
    Inserted(String),
    Released(Verdict),
}

type Log = Arc<Mutex<Vec<Seen>>>;

fn record(log: &Log, seen: Seen) {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(seen);
}

fn snapshot(composing: bool) -> FieldSnapshot {
    FieldSnapshot {
        field_id: 1,
        composing,
        app: "editor".into(),
        before: "The quick brown fox jumps over the lazy dog and ".into(),
        placement: Some(Placement::Inline(Rect {
            x: 10,
            y: 10,
            width: 1,
            height: 16,
        })),
        ..Default::default()
    }
}

struct Screen(Log);

impl Presenter for Screen {
    fn show(&mut self, cuts: &[String], _: Placement, _: &TextStyle, field: Option<Rect>) -> Drawn {
        record(&self.0, Seen::Shown(cuts.to_vec(), field));
        Drawn::Shown(0)
    }

    fn hide(&mut self) {
        record(&self.0, Seen::Hidden);
    }
}

struct Field {
    log: Log,
    inbox: Inbox,
    answer: Answer,
    composing: Arc<AtomicBool>,
}

#[derive(Clone, Copy)]
struct Answer {
    after: Option<Duration>,
    read_ms: u64,
}

impl Answer {
    const NOW: Self = Self {
        after: Some(Duration::ZERO),
        read_ms: 0,
    };
    const NEVER: Self = Self {
        after: None,
        read_ms: 0,
    };
}

fn report(inbox: &Inbox, composing: bool, served: Option<u64>) {
    let reading = Reading::Field(Box::new(snapshot(composing)), Some(BOX));
    inbox.post(Inbound::Report(Ok(Report::Reading(reading, served))));
}

impl Fields for Field {
    fn request(&self, id: u64) {
        record(&self.log, Seen::Requested(id));
        let Some(after) = self.answer.after else {
            return;
        };
        let (inbox, composing) = (self.inbox.clone(), self.composing.clone());
        if after.is_zero() {
            report(&inbox, composing.load(Ordering::SeqCst), Some(id));
            return;
        }
        std::thread::spawn(move || {
            std::thread::sleep(after);
            report(&inbox, composing.load(Ordering::SeqCst), Some(id));
        });
    }

    fn refresh(&self) {
        report(&self.inbox, self.composing.load(Ordering::SeqCst), None);
    }

    fn read_ms(&self) -> u64 {
        self.answer.read_ms
    }

    fn insert(&self, text: String, _: Target) {
        record(&self.log, Seen::Inserted(text));
        self.inbox.post(Inbound::Report(Ok(Report::Inserted(Ok(
            Inserted::Confirmed,
        )))));
    }

    fn set_config(&self, _: &Config) {}
}

struct Keys(Log);

impl Registrar for Keys {
    fn register(&self, id: i32, chord: &Chord) -> bool {
        record(&self.0, Seen::Registered(id, *chord));
        true
    }

    fn unregister(&self, id: i32) {
        record(&self.0, Seen::Unregistered(id));
    }
}

impl KeyCapture for Keys {
    fn resolve(&self, stroke: Stroke) -> Option<i32> {
        i32::try_from(stroke.keycode).ok()
    }

    fn is_down(&self, _: u32) -> bool {
        false
    }

    fn release(&self, verdict: Verdict, _: Stroke) {
        record(&self.0, Seen::Released(verdict));
    }

    fn send_tab_instead(&self, _: &Chord) -> Result<(), Fault> {
        Ok(())
    }
}

struct Model(Inbox);

impl Inference for Model {
    fn submit(&self, generation: u64, _: CompletionRequest) {
        self.0.post(Inbound::Done(
            generation,
            Ok(Completion {
                text: COMPLETION.into(),
                mean_logprob: Some(-0.5),
                first_word_logprob: None,
                tokens: 4,
                prompt_tokens_evaluated: 3,
                stop: StopReason::Sentence,
            }),
        ));
    }

    fn cancel(&self) {}

    fn warm(&self, _: CompletionRequest) {}

    fn reload(&self, _: Config) {}
}

struct Desk;

impl Host for Desk {
    fn notify(&self, _: String) {}

    fn open_config(&self, _: &Path, _: &Config) {}

    fn local_clock(&self) -> Option<(u32, u32)> {
        Some((12, 0))
    }

    fn inserts_by_paste(&self, _: &str) -> bool {
        false
    }
}

struct Session {
    inbox: Inbox,
    log: Log,
    accept: Chord,
    composing: Arc<AtomicBool>,
    thread: JoinHandle<Result<(), Fault>>,
}

fn config() -> Config {
    Config {
        check_updates: false,
        accept_race_ms: 0,
        ..Config::default()
    }
}

fn drive(
    config: Config,
    inbox: Inbox,
    inbound: Receiver<Inbound>,
    log: Log,
    answer: Answer,
    composing: Arc<AtomicBool>,
) -> Result<(), Fault> {
    let apps = config.apps;
    let ports = Ports {
        apps,
        host: Box::new(Desk),
        inference: Box::new(Model(inbox.clone())),
        presenter: Box::new(Screen(log.clone())),
        fields: Box::new(Field {
            log: log.clone(),
            inbox: inbox.clone(),
            answer,
            composing,
        }),
        capture: Capture::new(Keys(log)),
        paster: None,
        tray: None,
        held: Held::default(),
        current: Current::default(),
    };
    let options = Options::new(
        std::env::temp_dir().join("pith-shell-run-loop.toml"),
        ModelPreset::Granite4,
    );
    pith_shell::run(config, ports, inbox, inbound, options)
}

fn start(answer: Answer, composing: bool) -> Session {
    let config = config();
    let accept = config.keymap().accept_all[0];
    let log = Log::default();
    let composing = Arc::new(AtomicBool::new(composing));
    let (inbox, inbound) = Inbox::channel();
    let thread = {
        let (inbox, log, composing) = (inbox.clone(), log.clone(), composing.clone());
        std::thread::spawn(move || drive(config, inbox, inbound, log, answer, composing))
    };
    inbox.post(Inbound::Ready(Ok("fake".into())));
    report(&inbox, composing.load(Ordering::SeqCst), None);
    Session {
        inbox,
        log,
        accept,
        composing,
        thread,
    }
}

impl Session {
    fn seen(&self) -> Vec<Seen> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn wait_for<T>(&self, pick: impl Fn(&Seen) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(found) = self.seen().iter().find_map(&pick) {
                return found;
            }
            assert!(
                Instant::now() < deadline,
                "timed out, saw {:?}",
                self.seen()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn accept_id(&self) -> i32 {
        self.wait_for(|seen| match seen {
            Seen::Registered(id, chord) if *chord == self.accept => Some(*id),
            _ => None,
        })
    }

    fn press(&self, id: i32) -> Instant {
        let pressed = Instant::now();
        self.inbox.post(Inbound::Key(Stroke {
            keycode: u32::try_from(id).unwrap_or_default(),
            state: 0,
            time: 1,
            repeat: false,
        }));
        pressed
    }

    fn press_accept(&self) -> Instant {
        let id = self.accept_id();
        self.wait_for(|seen| matches!(seen, Seen::Shown(..)).then_some(()));
        self.press(id)
    }

    fn released(&self) -> Verdict {
        self.wait_for(|seen| match seen {
            Seen::Released(verdict) => Some(*verdict),
            _ => None,
        })
    }

    fn inserted(&self) -> Vec<String> {
        self.seen()
            .into_iter()
            .filter_map(|seen| match seen {
                Seen::Inserted(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    fn verdicts(&self) -> Vec<Verdict> {
        self.seen()
            .into_iter()
            .filter_map(|seen| match seen {
                Seen::Released(verdict) => Some(verdict),
                _ => None,
            })
            .collect()
    }

    fn finish(self) {
        self.inbox.post(Inbound::Quit);
        assert!(self.thread.join().is_ok_and(|outcome| outcome.is_ok()));
    }
}

#[test]
fn accept_key_inserts_the_suggestion_and_consumes_the_key() {
    let session = start(Answer::NOW, false);
    session.press_accept();
    assert_eq!(session.released(), Verdict::Consume);
    let inserted = session.wait_for(|seen| match seen {
        Seen::Inserted(text) => Some(text.clone()),
        _ => None,
    });
    assert!(inserted.contains(COMPLETION), "{inserted}");
    session.finish();
}

#[test]
fn the_suggestion_is_drawn_against_the_text_box() {
    let session = start(Answer::NOW, false);
    let field = session.wait_for(|seen| match seen {
        Seen::Shown(_, field) => Some(*field),
        _ => None,
    });
    assert_eq!(field, Some(BOX));
    session.finish();
}

#[test]
fn accept_key_passes_through_when_the_field_does_not_answer() {
    let session = start(Answer::NEVER, false);
    let pressed = session.press_accept();
    assert_eq!(session.released(), Verdict::Replay);
    assert!(pressed.elapsed() >= KEY_WAIT_FLOOR);
    assert!(session.inserted().is_empty());
    session.finish();
}

#[test]
fn a_slow_read_still_gets_the_key_and_the_app_never_sees_the_tab() {
    let session = start(
        Answer {
            after: Some(SLOW_READ),
            read_ms: 0,
        },
        false,
    );
    session.press_accept();
    assert_eq!(session.released(), Verdict::Consume);
    session.wait_for(|seen| matches!(seen, Seen::Inserted(_)).then_some(()));
    std::thread::sleep(LATE);
    assert_eq!(session.verdicts(), vec![Verdict::Consume]);
    session.finish();
}

#[test]
fn a_measured_slow_reader_gets_longer_to_answer() {
    let session = start(
        Answer {
            after: Some(SLOWER_READ),
            read_ms: MEASURED_READ_MS,
        },
        false,
    );
    session.press_accept();
    assert_eq!(session.released(), Verdict::Consume);
    session.wait_for(|seen| matches!(seen, Seen::Inserted(_)).then_some(()));
    std::thread::sleep(LATE);
    assert_eq!(session.verdicts(), vec![Verdict::Consume]);
    session.finish();
}

#[test]
fn an_answer_after_the_limit_gives_the_tab_to_the_app_and_inserts_nothing() {
    let session = start(
        Answer {
            after: Some(TOO_SLOW_READ),
            read_ms: MEASURED_READ_MS,
        },
        false,
    );
    let pressed = session.press_accept();
    assert_eq!(session.released(), Verdict::Replay);
    let waited = pressed.elapsed();
    assert!(waited >= KEY_WAIT_LIMIT, "{waited:?}");
    std::thread::sleep(LATE);
    assert!(session.inserted().is_empty());
    assert_eq!(session.verdicts(), vec![Verdict::Replay]);
    session.finish();
}

#[test]
fn a_composing_field_gets_no_suggestion_and_keeps_its_tab() {
    let session = start(Answer::NOW, true);
    session.press(FIRST_BINDING);
    assert_eq!(session.released(), Verdict::Replay);
    std::thread::sleep(LATE);
    let seen = session.seen();
    assert!(!seen.iter().any(|seen| matches!(seen, Seen::Shown(..))));
    assert!(
        !seen
            .iter()
            .any(|seen| matches!(seen, Seen::Registered(_, chord) if *chord == session.accept))
    );
    assert!(session.inserted().is_empty());
    session.finish();
}

#[test]
fn composing_that_starts_under_a_suggestion_hides_it_and_hands_the_tab_back() {
    let session = start(Answer::NOW, false);
    let id = session.accept_id();
    session.wait_for(|seen| matches!(seen, Seen::Shown(..)).then_some(()));
    session.composing.store(true, Ordering::SeqCst);
    session.press(id);
    assert_eq!(session.released(), Verdict::Replay);
    session.wait_for(|seen| (*seen == Seen::Unregistered(id)).then_some(()));
    assert!(session.seen().contains(&Seen::Hidden));
    assert!(session.inserted().is_empty());
    session.finish();
}
