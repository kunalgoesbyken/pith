use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{
    Backend, Config, ForegroundApp, Model, ModelPreset, Pause, Pauses, Setting, SkipReason, Status,
    log,
};

pub struct Preferences {
    saved: Config,
    pub pauses: Pauses,
    pub memory_paused: bool,
    config_path: Option<PathBuf>,
    recommended: ModelPreset,
    spelling: bool,
    fallback: Option<ModelPreset>,
}

impl Preferences {
    pub fn new(
        saved: Config,
        config_path: Option<PathBuf>,
        recommended: ModelPreset,
        spelling: bool,
    ) -> Self {
        Self {
            saved,
            pauses: Pauses::default(),
            memory_paused: false,
            config_path,
            recommended,
            spelling,
            fallback: None,
        }
    }

    pub fn saved(&self) -> &Config {
        &self.saved
    }

    pub fn config_path(&self) -> Option<&Path> {
        self.config_path.as_deref()
    }

    pub fn recommended(&self) -> ModelPreset {
        self.recommended
    }

    pub fn paused(&self) -> bool {
        self.pauses.active(&self.saved)
    }

    pub fn enabled(&self) -> bool {
        self.saved.enabled && !self.paused()
    }

    pub fn memory_state(&self) -> Option<bool> {
        self.saved.uses_memory().then_some(self.memory_paused)
    }

    pub fn shown_pause(&self) -> Option<Pause> {
        self.pauses.shown(&self.saved)
    }

    pub fn effective(&self) -> Config {
        let mut blocked_apps = self.saved.blocked_apps.clone();
        blocked_apps.extend(self.pauses.paused_apps().map(str::to_string));
        Config {
            blocked_apps,
            enabled: self.enabled(),
            long_memory: self.saved.long_memory && !self.memory_paused,
            typo_fix: self.saved.typo_fix && self.spelling,
            ..self.saved.clone()
        }
    }

    fn status(&self, model: &Model, skip: Option<SkipReason>, notice: Option<&str>) -> Status {
        Status {
            model: model.clone(),
            pause: self.shown_pause(),
            enabled: self.saved.enabled,
            skip,
            notice: notice.map(str::to_string),
        }
    }

    pub fn status_line(
        &self,
        model: &Model,
        skip: Option<SkipReason>,
        notice: Option<&str>,
    ) -> String {
        self.status(model, skip, notice).line()
    }

    pub fn status_summary(
        &self,
        model: &Model,
        skip: Option<SkipReason>,
        notice: Option<&str>,
    ) -> String {
        self.status(model, skip, notice).summary()
    }

    pub fn foreground_app(&self, name: &str) -> ForegroundApp {
        ForegroundApp {
            name: name.to_string(),
            access: self.saved.access(name),
            switch: self.saved.switch_app(name),
            paused_until: self.pauses.app_until(&self.saved, name).map(str::to_string),
        }
    }

    pub fn toggle(&mut self) -> &'static str {
        let turn_on = !self.saved.enabled || self.pauses.by_user();
        if turn_on {
            self.pauses.resume();
        }
        self.apply(&Setting::Enabled(turn_on));
        match (turn_on, self.enabled()) {
            (_, true) => "Pith is on",
            (true, false) => "Pith is on, paused while battery saver is on",
            (false, false) => "Pith is off",
        }
    }

    pub fn toggle_app_pause(&mut self, app: &str, clock: (u32, u32), now: SystemTime) -> bool {
        let current = self.foreground_app(app);
        if current.paused_until.is_some() {
            return self.pauses.resume_app(&self.saved, app);
        }
        current.can_pause() && self.pauses.start_app(&self.saved, app, clock, now)
    }

    pub fn apply(&mut self, setting: &Setting) {
        setting.apply(&mut self.saved);
        let Some(path) = &self.config_path else {
            return;
        };
        if let Err(error) = setting.persist(path, self.saved.apps) {
            log(&format!("settings not saved: {error}"));
        }
    }

    pub fn keep_fallback(&mut self, before: &Config, was_ready: bool) {
        let (old, now) = (
            before.backend(self.recommended),
            self.saved.backend(self.recommended),
        );
        if old == now {
            return;
        }
        self.fallback = match (was_ready, old, now) {
            (true, Backend::Preset(preset), _) => Some(preset),
            (false, _, Backend::Preset(_)) => self.fallback,
            _ => None,
        };
    }

    pub fn settled(&mut self) {
        self.fallback = None;
    }

    pub fn fall_back(&mut self) -> Option<ModelPreset> {
        self.fallback.take()
    }

    pub fn release_model(&mut self) -> bool {
        self.pauses.release_model(&self.saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preferences(config: Config) -> Preferences {
        Preferences::new(config, None, ModelPreset::Standard, true)
    }

    #[test]
    fn pausing_memory_turns_off_saving_and_using_without_touching_the_saved_choice() {
        let on = Config {
            long_memory: true,
            ..Config::default()
        };
        let mut prefs = preferences(on);
        assert_eq!(prefs.memory_state(), Some(false));
        assert!(prefs.effective().uses_memory());
        prefs.memory_paused = true;
        assert_eq!(prefs.memory_state(), Some(true));
        assert!(!prefs.effective().uses_memory());
        assert!(prefs.saved().long_memory);
    }

    #[test]
    fn a_pick_that_fails_falls_back_once_to_the_model_that_was_ready() {
        let mut prefs = preferences(Config::default());
        let before = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Large));
        prefs.keep_fallback(&before, true);
        assert_eq!(prefs.fall_back(), Some(ModelPreset::Standard));
        assert_eq!(prefs.fall_back(), None);
    }

    #[test]
    fn only_a_pick_made_while_a_model_was_ready_has_something_to_fall_back_to() {
        let mut prefs = preferences(Config::default());
        let before = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Large));
        prefs.keep_fallback(&before, false);
        assert_eq!(prefs.fall_back(), None);
        let ready = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Qwen35Large));
        prefs.keep_fallback(&ready, true);
        let downloading = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Granite4));
        prefs.keep_fallback(&downloading, false);
        assert_eq!(prefs.fall_back(), Some(ModelPreset::Large));
    }

    #[test]
    fn a_setting_that_keeps_the_model_and_a_ready_model_leave_no_fallback() {
        let mut prefs = preferences(Config::default());
        let before = prefs.saved().clone();
        prefs.apply(&Setting::Threads(2));
        prefs.keep_fallback(&before, true);
        assert_eq!(prefs.fall_back(), None);
        let before = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Large));
        prefs.keep_fallback(&before, true);
        prefs.settled();
        assert_eq!(prefs.fall_back(), None);
    }

    #[test]
    fn a_file_or_a_server_in_use_is_never_a_fallback() {
        let mut prefs = preferences(Config {
            remote_url: Some("https://example.com/v1".into()),
            ..Config::default()
        });
        let before = prefs.saved().clone();
        prefs.apply(&Setting::Model(ModelPreset::Large));
        prefs.keep_fallback(&before, true);
        assert_eq!(prefs.fall_back(), None);
        let mut file = preferences(Config {
            model_path: Some("custom.gguf".into()),
            ..Config::default()
        });
        let before = file.saved().clone();
        file.apply(&Setting::Model(ModelPreset::Large));
        file.keep_fallback(&before, true);
        assert_eq!(file.fall_back(), None);
    }

    #[test]
    fn the_tray_item_is_off_when_memory_is_off_or_leaves_this_pc() {
        assert_eq!(preferences(Config::default()).memory_state(), None);
        let remote = Config {
            long_memory: true,
            remote_url: Some("https://example.com/v1".into()),
            ..Config::default()
        };
        assert_eq!(preferences(remote).memory_state(), None);
    }
}
