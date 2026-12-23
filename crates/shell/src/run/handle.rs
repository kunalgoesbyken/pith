use pith_core::{
    Completion, Event, FieldSnapshot, MODEL_READY_NOTICE, Model, Rect, log, model_failed_notice,
};
use pith_infer::Stage;

use super::App;
use super::keyboard::HOLD_LIMIT;
use crate::fault::Fault;
use crate::field::{InsertError, Inserted, Reading, Report, Target};
use crate::host::TrayPanel;
use crate::inbox::Inbound;

pub(super) enum Flow {
    Continue,
    Stop,
    Fail(Fault),
}

impl App {
    pub(super) fn handle(&mut self, message: Inbound) -> Flow {
        match message {
            Inbound::Report(Ok(Report::Reading(reading, served))) => self.reading(reading, served),
            Inbound::Report(Ok(Report::Inserted(outcome))) => self.inserted(outcome),
            Inbound::Report(Err(error)) | Inbound::Failed(error) => return Flow::Fail(error),
            Inbound::Unpasted => {
                self.fields.refresh();
                self.dispatch(Event::InsertFailed);
            }
            Inbound::Quit => return Flow::Stop,
            Inbound::Done(generation, result) => self.completion_done(generation, result),
            Inbound::Ready(status) => self.model_ready(status),
            Inbound::Preparing(stage) => self.model_preparing(stage),
            Inbound::Command(command) => return self.command(command),
            Inbound::Tray(tray) => self.tray_ready(tray),
            Inbound::NoTray => self.tray_settled(false),
            Inbound::Key(stroke) => self.key_down(stroke),
            Inbound::Update(result, origin) => self.update_done(result, origin),
        }
        Flow::Continue
    }

    fn reading(&mut self, reading: Reading, served: Option<u64>) {
        let (snapshot, field): (Option<FieldSnapshot>, Option<Rect>) = match reading {
            Reading::Field(snapshot, field) => (Some(*snapshot), field),
            Reading::Nothing => (None, None),
        };
        self.field = field.filter(|_| snapshot.as_ref().is_none_or(|read| !read.single_line));
        self.current.set(snapshot.as_ref().map(|field| Target {
            field_id: field.field_id,
            app: field.app.clone(),
        }));
        if let Some(field) = &snapshot {
            self.shell.standing.set_app(&field.app);
        }
        let config = self.engine.config();
        let usable = config.enabled
            && snapshot
                .as_ref()
                .is_some_and(|field| !config.is_blocked(&field.app));
        self.keyboard.keys.set_trigger(usable);
        self.dispatch(Event::Field(snapshot));
        if self.keyboard.serves(served) {
            self.release_keys();
        }
    }

    fn inserted(&mut self, outcome: Result<Inserted, InsertError>) {
        let failed = !matches!(outcome, Ok(Inserted::Confirmed));
        self.effects.inserted(outcome, self.current.get().as_ref());
        if failed {
            self.dispatch(Event::InsertFailed);
        }
        if !self.effects.inserting(HOLD_LIMIT) {
            self.keyboard.let_go();
            if !self.keyboard.is_waiting() {
                self.timers.clear_key_deadline();
            }
        }
    }

    fn tray_ready(&mut self, tray: Box<dyn TrayPanel + Send>) {
        log("tray icon ready");
        self.shell.set_tray(tray);
        self.refresh();
        self.tray_settled(true);
    }

    fn model_ready(&mut self, status: Result<String, String>) {
        match status {
            Ok(name) => {
                log(&format!("ready ({name})"));
                if self.shell.set_model(Model::Ready) {
                    self.host.notify(MODEL_READY_NOTICE.to_string());
                }
            }
            Err(error) => {
                log(&format!("error: {error}"));
                if self.shell.standing.is_new_failure(&error) {
                    self.host.notify(model_failed_notice(&error));
                }
                self.shell.set_model(Model::Failed(error));
            }
        }
        self.refresh();
    }

    fn model_preparing(&mut self, stage: Stage) {
        match &stage {
            Stage::Downloading(transfer) if self.shell.is_download_milestone(transfer) => {
                log(&format!("downloading model, {}", transfer.describe()))
            }
            Stage::Downloading(_) => {}
            Stage::Loading { file } => log(&format!("loading {file}")),
        }
        self.shell.set_model(Model::from(&stage));
        self.refresh();
    }

    fn completion_done(&mut self, generation: u64, result: Result<Completion, String>) {
        self.effects.log_result(&result);
        self.dispatch(Event::Completed { generation, result });
    }
}
