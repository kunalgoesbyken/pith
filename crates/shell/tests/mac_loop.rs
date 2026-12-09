use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pith_core::{
    Chord, Completion, CompletionRequest, Config, Drawn, ModelPreset, Placement, Rect, Registrar,
    StopReason, TextStyle,
};
use pith_shell::mac::{APPS, MacLayout};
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

struct TextBox {
    typed: String,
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
        None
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
    shown: Mutex<Vec<Vec<String>>>,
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
    fn show(&mut self, cuts: &[String], _placement: Placement, _style: &TextStyle) -> Drawn {
        self.0
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(cuts.to_vec());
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
        pith_shell::mac::inserts_by_paste(app)
    }
}

fn wait_for(what: &str, ready: impl Fn() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_mac_field_is_read_suggested_and_filled_by_tab_through_the_shared_loop() {
    let typed = Arc::new(Mutex::new(TYPED.to_string()));
    let observed = Arc::new(Observed::default());
    let table = Arc::new(Table::new(MacLayout));
    let config = Config {
        check_updates: false,
        ..Config::with_apps(&APPS)
    };
    let (inbox, inbound) = Inbox::channel();
    let driver = inbox.clone();
    let looped = {
        let (typed, observed, table, config) = (
            typed.clone(),
            observed.clone(),
            table.clone(),
            config.clone(),
        );
        std::thread::spawn(move || {
            let reports = inbox.clone();
            let fields = PollingFields::spawn(
                move || Desk { typed },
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
    wait_for("a suggestion on screen", || {
        !observed
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
    assert_eq!(
        observed
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)[0]
            .first()
            .map(String::as_str),
        Some(COMPLETION)
    );
    wait_for("Tab to be taken over", || table.holds(TAB));
    std::thread::sleep(ACCEPT_RACE);
    driver.post(Inbound::Key(Stroke {
        keycode: TAB,
        state: 0,
        time: 1,
    }));
    wait_for("the text to be inserted", || {
        typed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_str()
            == "good morning every world"
    });
    wait_for("Tab to be given up", || {
        observed
            .released
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&(Verdict::Consume, TAB))
    });
    driver.post(Inbound::Quit);
    assert!(looped.join().is_ok_and(|outcome| outcome.is_ok()));
}
