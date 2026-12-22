use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use pith_core::{
    CheckOrigin, Completion, Event, FieldSnapshot, Glimpse, Model, SelectOutcome, SourceKind,
    Spelling, TrayCommand, log, log_app, skip_label,
};
use pith_infer::{Failure, Ready, Stage, UpdateCheck, Updater, check_for_update};
use windows::Win32::Foundation::HWND;

use super::App;
use super::dictation::{Spoken, VoiceEvent};
use super::memory::MeaningEvent;
use crate::control::Waker;
use crate::field::glance::Look;
use crate::onboarding::Event as OnboardingEvent;
use crate::settings::UiEvent;
use crate::sources::Pull;
use crate::tray::update::Update;

pub enum Inbound {
    Snapshot(Option<Box<FieldSnapshot>>, Option<u64>),
    Done(u64, Result<Completion, String>),
    Spelled(u64, Spelling),
    Selected(u64, SelectOutcome),
    Seen(Glimpse),
    AskRead(Look, isize, isize),
    Meaning(u64, MeaningEvent),
    Synced(SourceKind, u64, Box<Result<Option<Pull>, String>>),
    Voice(u64, VoiceEvent),
    Dictated(u64, Result<Spoken, String>),
    Ready(Result<Ready, Failure>),
    Preparing(Stage),
    Command(TrayCommand),
    Update(UpdateCheck, CheckOrigin),
    Ui(UiEvent),
    InsertFailed,
    Left,
}

#[derive(Clone)]
pub struct Inbox {
    sender: Sender<Inbound>,
    waker: Waker,
}

impl Inbox {
    pub fn channel() -> (Self, Receiver<Inbound>) {
        let (sender, receiver) = channel();
        let inbox = Self {
            sender,
            waker: Waker::default(),
        };
        (inbox, receiver)
    }

    pub fn post(&self, message: Inbound) {
        let _ = self.sender.send(message);
        self.waker.wake();
    }

    pub(super) fn attach(&self, control: HWND) {
        self.waker.attach(control);
    }
}

impl App {
    pub(super) fn drain(&mut self) -> bool {
        let mut quit = false;
        while let Ok(message) = self.inbound.try_recv() {
            match message {
                Inbound::Snapshot(snapshot, served) => {
                    self.snapshot_read(snapshot.map(|field| *field), served)
                }
                Inbound::Done(generation, result) => self.completion_done(generation, result),
                Inbound::Spelled(generation, spelling) => self.dispatch(Event::Spelled {
                    generation,
                    spelling,
                }),
                Inbound::Selected(id, outcome) => {
                    self.selection_answered(id);
                    self.dispatch(Event::Selected { id, outcome });
                    self.selection_handled();
                }
                Inbound::Seen(glimpse) => self.dispatch(Event::Seen(glimpse)),
                Inbound::AskRead(look, window, pressed_on) => {
                    self.ask_read(look, window, pressed_on)
                }
                Inbound::Meaning(epoch, event) => self.meaning_event(epoch, event),
                Inbound::Synced(kind, id, result) => self.sources_read(kind, id, *result),
                Inbound::Voice(epoch, event) => self.voice_event(epoch, event),
                Inbound::Dictated(job, result) => self.dictation_done(job, result),
                Inbound::Ready(status) => self.model_ready(status),
                Inbound::Preparing(stage) => self.model_preparing(stage),
                Inbound::Command(command) => quit |= self.command(command),
                Inbound::Update(result, origin) => self.update_done(result, origin),
                Inbound::Ui(event) => quit |= self.ui_event(event),
                Inbound::InsertFailed => self.dispatch(Event::InsertFailed),
                Inbound::Left => self.snapshot_read(None, None),
            }
        }
        quit
    }

    pub(super) fn start_update_check(&mut self, origin: CheckOrigin) {
        self.presenter.set_update(Update::Checking);
        self.refresh();
        let inbox = self.inbox.clone();
        let updater = self.updater.clone();
        let install = self.prefs.saved().check_updates;
        std::thread::spawn(move || inbox.post(Inbound::Update(check(updater, install), origin)));
    }

    pub(super) fn scheduled_update_check(&mut self) {
        if self.presenter.update().can_act()
            && !self.presenter.update().is_staged()
            && self
                .updates
                .due(self.prefs.saved().check_updates, SystemTime::now())
        {
            self.updates.begin();
            self.start_update_check(CheckOrigin::Scheduled);
        }
    }

    fn update_done(&mut self, result: UpdateCheck, origin: CheckOrigin) {
        log(&format!("update check: {result:?}"));
        let announce = self.updates.finished(
            self.prefs.saved().check_updates,
            SystemTime::now(),
            result.outcome(),
            origin,
        );
        let announced =
            announce && origin == CheckOrigin::Scheduled && self.prefs.saved().check_updates;
        match &result {
            UpdateCheck::Available(release) if announced => {
                self.presenter.notify(&format!(
                    "Pith {} is available. The release page is in the tray menu.",
                    release.version
                ));
            }
            UpdateCheck::Staged(release) if announced => {
                self.presenter.notify(&format!(
                    "Pith {} is ready. Choose Update ready in the tray menu to restart Pith.",
                    release.version
                ));
            }
            _ => {}
        }
        self.presenter.set_update(Update::Done(result));
        self.refresh();
    }

    fn snapshot_read(&mut self, snapshot: Option<FieldSnapshot>, served: Option<u64>) {
        self.presenter.standing.set_elevated(self.reader.blocked());
        self.presenter
            .standing
            .set_unreadable(self.reader.unreadable());
        self.dictation.remember_field(snapshot.as_ref());
        let app = snapshot.as_ref().map(|field| {
            if field.app.is_empty() {
                "an app Windows would not name".to_string()
            } else {
                field.app.clone()
            }
        });
        self.dispatch(Event::Field(snapshot));
        if let Some(app) = app {
            log_app(&format!("reading text in {app}"));
            if let Some(reason) = self.engine.skip() {
                log_app(&format!("no suggestion in {app}: {}", skip_label(reason)));
            }
        }
        if self.keyboard.serves(served) {
            self.release_keys();
        }
    }

    fn completion_done(&mut self, generation: u64, result: Result<Completion, String>) {
        self.effects.log_result(&result);
        self.dispatch(Event::Completed { generation, result });
    }

    fn model_ready(&mut self, status: Result<Ready, Failure>) {
        match status {
            Ok(ready) => {
                log(&format!("ready ({})", ready.name));
                self.presenter.forget_disk();
                self.presenter.local_runtime = ready.local_runtime;
                self.prefs.settled();
                self.model_changed(Model::Ready, OnboardingEvent::Ready);
            }
            Err(failure) => {
                log(&format!("error: {failure}"));
                if self.fall_back_from(&failure) {
                    return;
                }
                let error = failure.message;
                self.model_changed(
                    Model::Failed(error.clone()),
                    OnboardingEvent::Failed(error.clone()),
                );
                self.presenter.announce_model_failed(&error);
            }
        }
    }

    fn model_preparing(&mut self, stage: Stage) {
        let model = Model::from(&stage);
        match stage {
            Stage::Downloading(transfer) => {
                self.model_changed(model, OnboardingEvent::Progress(transfer))
            }
            Stage::Loading { file } => {
                log(&format!("loading {file}"));
                self.model_changed(model, OnboardingEvent::Loading);
            }
        }
    }

    fn model_changed(&mut self, model: Model, event: OnboardingEvent) {
        let arrived = self.presenter.standing.set_model(model);
        self.refresh();
        self.presenter.onboard(event);
        if arrived {
            self.presenter.announce_model_ready();
        }
    }
}

fn check(updater: Option<Arc<dyn Updater>>, install: bool) -> UpdateCheck {
    match updater {
        Some(updater) => updater.check(install),
        None => check_for_update(),
    }
}
