use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pith_core::{
    Chord, Completion, CompletionRequest, Config, Drawn, ModelPreset, Placement, Rect, Registrar,
    StopReason, TextStyle,
};
use pith_shell::macos::{APPS, MacLayout};
use pith_shell::{
    Accessibility, Capture, Current, Fault, Focused, Held, Host, Inbound, Inbox, Inference,
    InsertError, Inserted, KeyCapture, Options, PollingFields, Ports, Presenter, Role, Stroke,
    Table, Target, Verdict, run,
};

const TAB: u32 = 48;
const APP: &str = "com.apple.TextEdit";
const COMPLETION: &str = "ld";
const TYPED: &str = "good morning every wor";
const FIELD: u64 = 7;
const WAIT: Duration = Duration::from_secs(20);
const ACCEPT_RACE: Duration = Duration::from_millis(400);
const QUIET: Duration = Duration::from_millis(800);
const BOX: Rect = Rect {
    x: 80,
    y: 150,
    width: 400,
    height: 120,
};

struct TextBox {
    typed: String,
    marked: bool,
}

impl Focused for TextBox {
    fn id(&self) -> u64 {
        FIELD
    }

    fn app(&self) -> Option<String> {
        Some(APP.to_string())
    }

    fn pid(&self) -> u32 {
        1
    }

    fn role(&self) -> Role {
        Role::Text
    }

    fn position(&self) -> Option<(i32, i32)> {
        let length = self.typed.chars().count() as i32;
        Some((length, length))
    }

    fn text(&self, start: i32, end: i32) -> Option<String> {
        Some(
            self.typed
                .chars()
                .skip(start as usize)
                .take((end - start) as usize)
                .collect(),
        )
    }

    fn glyph(&self, offset: i32) -> Option<Rect> {
        Some(Rect {
            x: 100 + offset * 8,
            y: 200,
            width: 8,
            height: 18,
        })
    }

    fn element(&self) -> Option<Rect> {
        Some(BOX)
    }

    fn composing(&self) -> bool {
        self.marked
    }

    fn has_selection(&self) -> bool {
        false
    }

    fn style(&self, _caret: i32) -> TextStyle {
        TextStyle::default()
    }

    fn window_title(&self) -> String {
        "Untitled".to_string()
    }
}

struct Desk {
    typed: Arc<Mutex<String>>,
    marked: Arc<AtomicBool>,
}

impl Accessibility for Desk {
    type Focus = TextBox;

    fn focused(&mut self) -> Option<TextBox> {
        Some(TextBox {
            typed: self
                .typed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            marked: self.marked.load(Ordering::SeqCst),
        })
    }

    fn works(&mut self) -> Vec<Rect> {
        vec![Rect {
            x: 0,
            y: 0,
            width: 1600,
            height: 900,
        }]
    }

    fn insert(&mut self, text: &str, target: &Target) -> Result<Inserted, InsertError> {
        if target.field_id != FIELD {
            return Err(InsertError::NoField);
        }
        self.typed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_str(text);
        Ok(Inserted::Confirmed)
    }
}

#[derive(Default)]
struct Observed {
    shown: Mutex<Vec<(Vec<String>, Option<Rect>)>>,
    released: Mutex<Vec<(Verdict, u32)>>,
}

struct Keys {
    table: Arc<Table<MacLayout>>,
    observed: Arc<Observed>,
}

impl Registrar for Keys {
    fn register(&self, id: i32, chord: &Chord) -> bool {
        self.table.register(id, chord)
    }

    fn unregister(&self, id: i32) {
        self.table.unregister(id);
    }
}

impl KeyCapture for Keys {
    fn resolve(&self, stroke: Stroke) -> Option<i32> {
        self.table.resolve(stroke.keycode, stroke.state)
    }

    fn is_down(&self, _keycode: u32) -> bool {
        false
    }

    fn release(&self, verdict: Verdict, stroke: Stroke) {
        self.observed
            .released
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((verdict, stroke.keycode));
    }

    fn send_tab_instead(&self, _chord: &Chord) -> Result<(), Fault> {
        Ok(())
    }
}

struct Screen(Arc<Observed>);

impl Presenter for Screen {
    fn show(
        &mut self,
        cuts: &[String],
        _placement: Placement,
        _style: &TextStyle,
        field: Option<Rect>,
    ) -> Drawn {
        self.0
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((cuts.to_vec(), field));
        Drawn::Shown(0)
    }

    fn hide(&mut self) {}
}

struct Model(Inbox);

impl Inference for Model {
    fn submit(&self, generation: u64, _request: CompletionRequest) {
        self.0.post(Inbound::Done(
            generation,
            Ok(Completion {
                text: COMPLETION.to_string(),
                mean_logprob: Some(-0.1),
                first_word_logprob: Some(-0.1),
                tokens: 2,
                prompt_tokens_evaluated: 4,
                stop: StopReason::EndOfText,
            }),
        ));
    }

    fn cancel(&self) {}

    fn warm(&self, _request: CompletionRequest) {}

    fn reload(&self, _config: Config) {}
}

struct Quiet;

impl Host for Quiet {
    fn notify(&self, _text: String) {}

    fn open_config(&self, _path: &Path, _config: &Config) {}

    fn local_clock(&self) -> Option<(u32, u32)> {
        Some((12, 0))
    }

    fn inserts_by_paste(&self, app: &str) -> bool {
        APPS.inserts_by_paste(app)
    }
}

fn wait_for(what: &str, ready: impl Fn() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

struct Loop {
    typed: Arc<Mutex<String>>,
    marked: Arc<AtomicBool>,
    observed: Arc<Observed>,
    table: Arc<Table<MacLayout>>,
    driver: Inbox,
    looped: std::thread::JoinHandle<Result<(), Fault>>,
}

fn start(marked: bool) -> Loop {
    let typed = Arc::new(Mutex::new(TYPED.to_string()));
    let marked = Arc::new(AtomicBool::new(marked));
    let observed = Arc::new(Observed::default());
    let table = Arc::new(Table::new(MacLayout));
    let config = Config {
        check_updates: false,
        ..Config::with_apps(&APPS)
    };
    let (inbox, inbound) = Inbox::channel();
    let driver = inbox.clone();
    let looped = {
        let (typed, marked, observed, table) = (
            typed.clone(),
            marked.clone(),
            observed.clone(),
            table.clone(),
        );
        std::thread::spawn(move || {
            let reports = inbox.clone();
            let fields = PollingFields::spawn(
                move || Desk { typed, marked },
                config.clone(),
                0,
                move |report| reports.post(Inbound::Report(report)),
            )?;
            let ports = Ports {
                apps: &APPS,
                host: Box::new(Quiet),
                inference: Box::new(Model(inbox.clone())),
                presenter: Box::new(Screen(observed.clone())),
                fields: Box::new(fields),
                capture: Capture::new(Keys { table, observed }),
                paster: None,
                tray: None,
                held: Held::default(),
                current: Current::default(),
            };
            let options = Options::new(
                std::env::temp_dir().join("pith-shell-mac-loop.toml"),
                ModelPreset::ALL[0],
            );
            run(config, ports, inbox, inbound, options)
        })
    };
    Loop {
        typed,
        marked,
        observed,
        table,
        driver,
        looped,
    }
}

impl Loop {
    fn shown(&self) -> Vec<(Vec<String>, Option<Rect>)> {
        self.observed
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn finish(self) {
        self.driver.post(Inbound::Quit);
        assert!(self.looped.join().is_ok_and(|outcome| outcome.is_ok()));
    }
}

#[test]
fn a_mac_field_is_read_suggested_and_filled_by_tab_through_the_shared_loop() {
    let session = start(false);
    wait_for("a suggestion on screen", || !session.shown().is_empty());
    let (cuts, field) = session.shown()[0].clone();
    assert_eq!(cuts.first().map(String::as_str), Some(COMPLETION));
    assert_eq!(field, Some(BOX));
    wait_for("Tab to be taken over", || session.table.holds(TAB));
    std::thread::sleep(ACCEPT_RACE);
    session.driver.post(Inbound::Key(Stroke {
        keycode: TAB,
        state: 0,
        time: 1,
        repeat: false,
    }));
    wait_for("the text to be inserted", || {
        session
            .typed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_str()
            == "good morning every world"
    });
    wait_for("Tab to be given up", || {
        session
            .observed
            .released
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&(Verdict::Consume, TAB))
    });
    session.finish();
}

#[test]
fn a_mac_field_with_marked_text_is_left_alone_until_the_text_is_committed() {
    let session = start(true);
    std::thread::sleep(QUIET);
    assert!(session.shown().is_empty());
    assert!(!session.table.holds(TAB));
    session.marked.store(false, Ordering::SeqCst);
    wait_for("a suggestion once nothing is marked", || {
        !session.shown().is_empty()
    });
    wait_for("Tab to be taken over", || session.table.holds(TAB));
    session.finish();
}
