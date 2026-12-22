use std::path::Path;
use std::time::{Duration, SystemTime};

use pith_core::{CheckOrigin, Event, PauseSpan, TrayCommand, log};
use pith_infer::{UpdateCheck, check_for_update};

use super::handle::Flow;
use super::{App, Start};
use crate::inbox::Inbound;

const PAUSE_CHECK: Duration = Duration::from_secs(5);
const UPDATE_POLL: Duration = Duration::from_secs(60 * 60);
const WELCOME_WITHOUT_TRAY: &str = "Pith is running without a tray icon because this desktop shows none. Run pith --settings to open its settings file.";

impl App {
    pub(super) fn begin(&mut self, start: Start) {
        match start {
            Start::Tray => {}
            Start::Home => self.open_settings(),
            Start::Welcome(marker) => self.welcome(&marker),
        }
    }

    pub(super) fn command(&mut self, command: TrayCommand) -> Flow {
        match command {
            TrayCommand::Pause(span) => self.pause(span),
            TrayCommand::Resume => self.resume(),
            TrayCommand::ResumeApp(app) => self.dispatch(Event::Resume(app)),
            TrayCommand::ChangeApp => self.change_foreground_app(),
            TrayCommand::PauseApp => self.toggle_app_pause(),
            TrayCommand::PauseMemory(_)
            | TrayCommand::ResumeMemory
            | TrayCommand::ForgetItem
            | TrayCommand::ForgetApp
            | TrayCommand::KeepNothing => {}
            TrayCommand::Open => self.open_settings(),
            TrayCommand::Retry => self.retry_model(),
            TrayCommand::Quit => return Flow::Stop,
        }
        Flow::Continue
    }

    pub(super) fn expire_pause(&mut self) {
        if self.prefs.pauses.expire(SystemTime::now()) {
            self.sync();
        }
        self.lapse_auto_pauses();
        self.watch_pause();
    }

    fn welcome(&mut self, marker: &Path) {
        self.shell.welcome_due = true;
        if self.shell.has_tray() {
            self.tray_settled(true);
        }
        if let Err(error) = std::fs::write(marker, "") {
            log(&format!("welcome marker not written: {error}"));
        }
    }

    pub(super) fn tray_settled(&mut self, present: bool) {
        if std::mem::take(&mut self.shell.welcome_due) {
            let text = if present {
                format!("Pith is running. Its icon is in the {}.", self.tray_place)
            } else {
                WELCOME_WITHOUT_TRAY.to_string()
            };
            self.host.notify(text);
        }
    }

    fn open_settings(&self) {
        log("settings requested");
        if let Some(path) = self.prefs.config_path() {
            self.host.open_config(path, self.prefs.saved());
        }
        if !self.shell.has_tray() {
            self.host
                .notify(self.shell.standing.status_line(&self.prefs));
        }
    }

    fn retry_model(&mut self) {
        if !self.shell.standing.can_retry() {
            return;
        }
        self.shell.retrying();
        self.inference.reload(self.prefs.saved().clone());
        self.refresh();
    }

    fn pause(&mut self, span: PauseSpan) {
        let Some(clock) = self.host.local_clock() else {
            log("pause not started: the local time is unavailable");
            return;
        };
        self.prefs.pauses.start(span, clock, SystemTime::now());
        self.sync();
    }

    pub(super) fn scheduled_update_check(&mut self) {
        self.timers.start_update_check(UPDATE_POLL);
        if self
            .updates
            .due(self.prefs.saved().check_updates, SystemTime::now())
        {
            self.updates.begin();
            let inbox = self.inbox.clone();
            std::thread::spawn(move || {
                inbox.post(Inbound::Update(check_for_update(), CheckOrigin::Scheduled))
            });
        }
    }

    pub(super) fn update_done(&mut self, result: UpdateCheck, origin: CheckOrigin) {
        log(&format!("update check: {result:?}"));
        let announce = self.updates.finished(
            self.prefs.saved().check_updates,
            SystemTime::now(),
            result.outcome(),
            origin,
        );
        if let UpdateCheck::Available(release) = result
            && announce
            && self.prefs.saved().check_updates
        {
            self.host.notify(format!(
                "Pith {} is available: {}",
                release.version, release.url
            ));
        }
    }

    pub(super) fn toggle(&mut self) {
        let notice = self.prefs.toggle();
        self.sync();
        self.host.notify(notice.to_string());
    }

    fn toggle_app_pause(&mut self) {
        let (Some(app), Some(clock)) = (
            self.shell.standing.app().map(str::to_string),
            self.host.local_clock(),
        ) else {
            return;
        };
        if self.prefs.toggle_app_pause(&app, clock, SystemTime::now()) {
            self.sync();
        }
    }

    fn resume(&mut self) {
        if self.prefs.pauses.resume() {
            self.sync();
        }
    }

    fn change_foreground_app(&mut self) {
        let Some(setting) = self
            .shell
            .standing
            .app()
            .and_then(|app| self.prefs.saved().switch_app(app))
        else {
            return;
        };
        self.prefs.apply(&setting);
        self.forget_excluded_style();
        self.sync();
    }

    fn sync(&mut self) {
        let config = self.prefs.effective();
        self.fields.set_config(&config);
        let enabled = config.enabled;
        self.dispatch(Event::SetConfig(Box::new(config)));
        if !enabled {
            self.keyboard.keys.set_trigger(false);
        }
        self.watch_pause();
    }

    pub(super) fn watch_pause(&mut self) {
        if self.prefs.pauses.runs_out() || !self.shell.auto_paused.is_empty() {
            self.timers.start_pause_check(PAUSE_CHECK);
        }
    }
}
