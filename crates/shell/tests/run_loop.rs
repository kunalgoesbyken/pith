use std::path::Path;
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
const KEY_DEADLINE_FLOOR: Duration = Duration::from_millis(140);

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Shown(Vec<String>),
    Registered(i32, Chord),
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

fn snapshot() -> FieldSnapshot {
    FieldSnapshot {
        field_id: 1,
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
    fn show(&mut self, cuts: &[String], _: Placement, _: &TextStyle) -> Drawn {
        record(&self.0, Seen::Shown(cuts.to_vec()));
        Drawn::Shown(0)
    }

    fn hide(&mut self) {}
}

struct Field {
    log: Log,
    inbox: Inbox,
    answers: bool,
}

impl Field {
    fn report(&self, served: Option<u64>) {
        let reading = Reading::Field(Box::new(snapshot()));
        self.inbox
            .post(Inbound::Report(Ok(Report::Reading(reading, served))));
    }
}

impl Fields for Field {
    fn request(&self, id: u64) {
        record(&self.log, Seen::Requested(id));
        if self.answers {
            self.report(Some(id));
        }
    }

    fn refresh(&self) {
        self.report(None);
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

    fn unregister(&self, _: i32) {}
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
    answers: bool,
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
            answers,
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

fn start(answers: bool) -> Session {
    let config = config();
    let accept = config.keymap().accept_all[0];
    let log = Log::default();
    let (inbox, inbound) = Inbox::channel();
    let thread = {
        let (inbox, log) = (inbox.clone(), log.clone());
        std::thread::spawn(move || drive(config, inbox, inbound, log, answers))
    };
    inbox.post(Inbound::Ready(Ok("fake".into())));
    inbox.post(Inbound::Report(Ok(Report::Reading(
        Reading::Field(Box::new(snapshot())),
        None,
    ))));
    Session {
        inbox,
        log,
        accept,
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

    fn press_accept(&self) -> Instant {
        let id = self.wait_for(|seen| match seen {
            Seen::Registered(id, chord) if *chord == self.accept => Some(*id),
            _ => None,
        });
        self.wait_for(|seen| matches!(seen, Seen::Shown(_)).then_some(()));
        let pressed = Instant::now();
        self.inbox.post(Inbound::Key(Stroke {
            keycode: u32::try_from(id).unwrap_or_default(),
            state: 0,
            time: 1,
        }));
        pressed
    }

    fn finish(self) {
        self.inbox.post(Inbound::Quit);
        assert!(self.thread.join().is_ok_and(|outcome| outcome.is_ok()));
    }
}

#[test]
fn accept_key_inserts_the_suggestion_and_consumes_the_key() {
    let session = start(true);
    session.press_accept();
    let verdict = session.wait_for(|seen| match seen {
        Seen::Released(verdict) => Some(*verdict),
        _ => None,
    });
    assert_eq!(verdict, Verdict::Consume);
    let inserted = session.wait_for(|seen| match seen {
        Seen::Inserted(text) => Some(text.clone()),
        _ => None,
    });
    assert!(inserted.contains(COMPLETION), "{inserted}");
    session.finish();
}

#[test]
fn accept_key_passes_through_when_the_field_does_not_answer() {
    let session = start(false);
    let pressed = session.press_accept();
    let verdict = session.wait_for(|seen| match seen {
        Seen::Released(verdict) => Some(*verdict),
        _ => None,
    });
    assert_eq!(verdict, Verdict::Replay);
    assert!(pressed.elapsed() >= KEY_DEADLINE_FLOOR);
    assert!(
        !session
            .seen()
            .iter()
            .any(|seen| matches!(seen, Seen::Inserted(_)))
    );
    session.finish();
}
