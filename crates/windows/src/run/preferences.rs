use std::path::PathBuf;
use std::time::SystemTime;

use pith_core::{
    CONFIG_FILE, Config, Event, Model, ModelPreset, PauseSpan, Preferences, Setting, log,
};
use pith_infer::{Failure, find_local, remove_model};

use super::App;
use crate::host::clock::local_time;
use crate::host::power::Power;
use crate::onboarding::Event as OnboardingEvent;

pub(super) fn read_power(prefs: &mut Preferences) -> bool {
    prefs
        .pauses
        .set_battery_saver(Power::read() == Power::BatterySaver)
}

fn local_clock() -> (u32, u32) {
    let now = local_time();
    (u32::from(now.wHour), u32::from(now.wMinute))
}

impl App {
    pub(super) fn sync(&mut self) {
        let config = self.prefs.effective();
        self.keyboard.rebind(&config.keymap());
        self.reader.set_config(&config);
        self.glance.set_config(&config);
        self.overlay.set_opacity(config.ghost_opacity);
        self.overlay.set_hide_from_capture(config.hide_from_capture);
        self.hide_ask_from_capture(config.hide_from_capture);
        self.presenter.hide_from_capture(config.hide_from_capture);
        let enabled = config.enabled;
        self.dispatch(Event::SetConfig(Box::new(config)));
        self.keyboard.set_trigger(enabled);
        self.keyboard.set_ask(self.engine.config().uses_ask());
        self.hold_ask_key();
        if !self.engine.config().uses_ask() {
            self.close_ask();
        }
        if self.prefs.release_model() {
            self.worker.unload();
        }
        self.refresh();
    }

    pub(super) fn repair_config(&mut self) {
        let before = self.prefs.saved().clone();
        if let Err(error) = self.prefs.repair() {
            log(&format!("{CONFIG_FILE} not repaired: {error}"));
            self.presenter
                .notify(&format!("Pith could not reset {CONFIG_FILE}."));
        }
        self.forget_excluded_style();
        self.forget_excluded_memory();
        self.applied(&before);
    }

    pub(super) fn change(&mut self, setting: Setting) {
        let before = self.prefs.saved().clone();
        self.prefs.apply(&setting);
        self.forget_excluded_style();
        self.forget_excluded_memory();
        if let Setting::GhostOpacity(_) = setting {
            self.overlay.set_opacity(self.prefs.saved().ghost_opacity);
            self.presenter.refresh_settings(&self.prefs);
            return;
        }
        self.applied(&before);
    }

    pub(super) fn skip_word(&mut self, word: String) {
        self.change(Setting::TypoSkip(word));
        self.presenter
            .notify("Pith will leave that word alone. Forget it in Settings, General.");
    }

    fn applied(&mut self, before: &Config) {
        let backend_changed = !before.same_backend(self.prefs.saved(), self.prefs.recommended());
        if backend_changed {
            let was_ready = *self.presenter.standing.model() == Model::Ready;
            self.prefs.keep_fallback(before, was_ready);
            self.reload_model();
        }
        self.sync();
        self.sync_meaning();
        self.sync_sources();
        self.sync_dictation();
        self.publish_waiting();
    }

    pub(super) fn models_folder(&self) -> Option<PathBuf> {
        let folders = self.folders.as_ref()?;
        Some(folders.models(self.prefs.saved()))
    }

    pub(super) fn fall_back_from(&mut self, failure: &Failure) -> bool {
        if failure.keeps_model {
            return false;
        }
        let Some(previous) = self.prefs.fall_back() else {
            return false;
        };
        let saved = self
            .models_folder()
            .is_some_and(|dir| find_local(&dir, previous.spec()).is_some());
        if !saved {
            return false;
        }
        let failed = self.prefs.saved().preset(self.prefs.recommended());
        self.change(Setting::Model(previous));
        self.presenter.notify(&format!(
            "{} could not start ({}). Pith went back to {}.",
            failed.label(),
            failure.message.trim_end_matches('.'),
            previous.label()
        ));
        true
    }

    pub(super) fn retry_model(&mut self) {
        if !self.presenter.standing.can_retry() {
            return;
        }
        self.presenter.onboard(OnboardingEvent::Retry);
        self.reload_model();
    }

    pub(super) fn use_model_file(&mut self, file: PathBuf) {
        match Setting::ModelPath(Some(file)).checked(self.prefs.saved()) {
            Ok(setting) => self.change(setting),
            Err(message) => self.presenter.onboard(OnboardingEvent::Failed(message)),
        }
    }

    pub(super) fn delete_model(&mut self, preset: ModelPreset) {
        let in_use = self
            .prefs
            .saved()
            .uses_preset(self.prefs.recommended(), preset);
        let Some(dir) = self.models_folder().filter(|_| !in_use) else {
            log(&format!("model not deleted: {} is in use", preset.label()));
            return;
        };
        match remove_model(&dir, preset.spec()) {
            Ok(()) => log(&format!("deleted model {}", preset.label())),
            Err(error) => {
                log(&format!("model {} not deleted: {error}", preset.label()));
                self.presenter.notify(&format!(
                    "Pith could not delete {}: {error}",
                    preset.label()
                ));
            }
        }
        self.presenter.forget_disk();
        self.presenter.refresh_settings(&self.prefs);
    }

    fn reload_model(&mut self) {
        self.presenter.standing.reload();
        self.worker.reload(self.prefs.saved().clone());
        self.refresh();
    }

    pub(super) fn pause_memory(&mut self, span: PauseSpan) {
        self.prefs
            .pauses
            .start_memory(span, local_clock(), SystemTime::now());
        self.sync();
    }

    pub(super) fn resume_memory(&mut self) {
        if self.prefs.pauses.resume_memory() {
            self.sync();
        }
    }

    pub(super) fn toggle(&mut self) {
        let notice = self.prefs.toggle();
        self.sync();
        self.presenter.notify(notice);
    }

    pub(super) fn toggle_app_pause(&mut self) {
        let Some(app) = self.presenter.standing.app().map(str::to_string) else {
            return;
        };
        if self
            .prefs
            .toggle_app_pause(&app, local_clock(), SystemTime::now())
        {
            self.sync();
        }
    }

    pub(super) fn pause(&mut self, span: PauseSpan) {
        self.prefs
            .pauses
            .start(span, local_clock(), SystemTime::now());
        self.sync();
    }

    pub(super) fn resume(&mut self) {
        if self.prefs.pauses.resume() {
            self.sync();
        }
    }

    pub(super) fn expire_pause(&mut self) {
        if self.prefs.pauses.expire(SystemTime::now()) {
            self.sync();
        }
    }

    pub(super) fn power_changed(&mut self) {
        if read_power(&mut self.prefs) {
            self.sync();
        }
    }
}
