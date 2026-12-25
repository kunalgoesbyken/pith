use pith_core::{CheckOrigin, Event, TrayCommand, log};
use pith_infer::UpdateCheck;

use super::App;
use super::confirm::Confirm;
use crate::host::open::{open_path, open_target};
use crate::host::rival;
use crate::settings::{UiEvent, take_events};
use crate::tray::TrayEvent;
use crate::tray::update::Update;

impl App {
    pub(super) fn ui_events(&mut self) -> bool {
        take_events().into_iter().any(|event| self.ui_event(event))
    }

    pub(super) fn ui_event(&mut self, event: UiEvent) -> bool {
        match event {
            UiEvent::Apply(setting) => match setting.checked(self.prefs.saved()) {
                Ok(setting) => self.change(setting),
                Err(error) => log(&format!("setting refused: {error}")),
            },
            UiEvent::OpenDataFolder => {
                if let Some(dir) = &self.data_dir {
                    let _ = std::fs::create_dir_all(dir);
                    open_path(dir);
                }
            }
            UiEvent::OpenModelsFolder => {
                if let Some(dir) = self.models_folder() {
                    let _ = std::fs::create_dir_all(&dir);
                    open_path(&dir);
                }
            }
            UiEvent::DeleteData => {
                if let Some(dir) = self.data_dir.clone() {
                    let chosen_folder = self.prefs.saved().models_dir.is_some();
                    self.confirm(Confirm::DeleteData(dir, chosen_folder));
                }
            }
            UiEvent::DeleteModel(preset) => self.delete_model(preset),
            UiEvent::Command(command) => return self.command(command),
            UiEvent::CopyDiagnostics => self.copy_diagnostics(),
            UiEvent::ReportProblem => self.report_problem(),
            UiEvent::OpenConfigFile => {
                if let Some(path) = self.prefs.config_path() {
                    open_path(path);
                }
            }
            UiEvent::RepairConfig => self.repair_config(),
            UiEvent::StartWithWindows(enabled) => {
                self.presenter.choose_autostart(enabled);
                self.presenter.refresh_settings(&self.prefs);
            }
            UiEvent::ResetStats => self.reset_stats(),
            UiEvent::ForgetSentence { app, text } => self.forget_sentence(&app, &text),
            UiEvent::ForgetPerson { key } => self.forget_person(&key),
            UiEvent::ForgetStyle => self.confirm(Confirm::ForgetStyle),
            UiEvent::SaveAbout(text) => {
                self.save_about(&text);
            }
            UiEvent::AddAbout(lines) => {
                self.add_about(lines);
            }
            UiEvent::ForgetAbout => self.confirm(Confirm::ForgetAbout),
            UiEvent::ForgetMemory(text) => self.forget_memory(&text),
            UiEvent::ForgetMemories(texts) => self.confirm(Confirm::ForgetResults(texts)),
            UiEvent::ForgetWindow { app, title } => self.forget_window(&app, &title),
            UiEvent::ForgetLast(span) => self.forget_last(span),
            UiEvent::ForgetAllMemory => self.confirm(Confirm::ForgetMemory),
            UiEvent::ExportMemory(path) => self.export_memory(&path),
            UiEvent::ImportMemory(path) => self.import_memory(&path),
            UiEvent::ClearWaiting(key) => self.clear_waiting(&key),
            UiEvent::RetryMeaning => self.retry_meaning(),
            UiEvent::SetCalendar(link) => self.set_calendar(&link),
            UiEvent::ForgetSource(kind) => self.confirm(Confirm::ForgetSource(kind)),
            UiEvent::RefreshSources => self.refresh_sources(),
            UiEvent::RetryDictation => self.retry_dictation(),
            UiEvent::KeepNoticed(line) => self.keep_noticed(line),
            UiEvent::DropNoticed(line) => self.drop_noticed(&line),
            UiEvent::OpenTypingSettings => open_target(rival::TYPING_SETTINGS_PAGE),
            UiEvent::Closed => self.presenter.close_settings(),
        }
        false
    }

    pub(super) fn tray_commands(&mut self) -> bool {
        while let Some(event) = self.presenter.next_tray_event() {
            match event {
                TrayEvent::Command(command) => {
                    if self.command(command) {
                        return true;
                    }
                }
                TrayEvent::Update => {
                    if self.update_clicked() {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(super) fn command(&mut self, command: TrayCommand) -> bool {
        match command {
            TrayCommand::Pause(span) => self.pause(span),
            TrayCommand::Resume => self.resume(),
            TrayCommand::ResumeApp(app) => self.dispatch(Event::Resume(app)),
            TrayCommand::ChangeApp => self.change_foreground_app(),
            TrayCommand::PauseApp => self.toggle_app_pause(),
            TrayCommand::PauseMemory(span) => self.pause_memory(span),
            TrayCommand::ResumeMemory => self.resume_memory(),
            TrayCommand::ForgetItem => self.forget_last_item(),
            TrayCommand::ForgetApp => self.forget_last_app(),
            TrayCommand::KeepNothing => self.keep_nothing_from_window(),
            TrayCommand::Open => self.presenter.open_settings(&self.prefs),
            TrayCommand::Retry => self.retry_model(),
            TrayCommand::Quit => return true,
        }
        false
    }
}

impl App {
    fn update_clicked(&mut self) -> bool {
        match self.presenter.update() {
            Update::Done(UpdateCheck::Available(release)) => open_target(&release.url),
            Update::Done(UpdateCheck::Staged(_)) => return self.restart_to_update(),
            Update::Checking => {}
            Update::Idle | Update::Done(_) => self.start_update_check(CheckOrigin::Manual),
        }
        false
    }

    fn restart_to_update(&mut self) -> bool {
        let Some(updater) = &self.updater else {
            return false;
        };
        match updater.restart() {
            Ok(()) => true,
            Err(error) => {
                log(&format!("update not applied: {error}"));
                self.presenter
                    .notify("Pith could not restart to update. Try again, or restart Pith.");
                false
            }
        }
    }

    fn change_foreground_app(&mut self) {
        let Some(setting) = self
            .presenter
            .standing
            .app()
            .and_then(|app| self.prefs.saved().switch_app(app))
        else {
            return;
        };
        self.change(setting);
    }
}
