use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config::patch::read;
use crate::session::why::Quiet;
use crate::{
    Backend, Config, ForegroundApp, Model, ModelPreset, Notice, Pause, Pauses, Setting, SkipReason,
    Status, Why, log,
};

#[derive(Default)]
struct FileState {
    problem: Option<String>,
    locked: bool,
    refused: Option<String>,
}

pub struct Preferences {
    saved: Config,
    pub pauses: Pauses,
    config_path: Option<PathBuf>,
    recommended: ModelPreset,
    spelling: bool,
    replacing: bool,
    fallback: Option<ModelPreset>,
    file: FileState,
}

impl Preferences {
    pub fn new(
        saved: Config,
        config_path: Option<PathBuf>,
        recommended: ModelPreset,
        spelling: bool,
    ) -> Self {
        let mut prefs = Self {
            saved,
            pauses: Pauses::default(),
            config_path,
            recommended,
            spelling,
            replacing: false,
            fallback: None,
            file: FileState::default(),
        };
        prefs.read_file();
        prefs
    }

    fn read_file(&mut self) {
        let Some(path) = &self.config_path else {
            return;
        };
        let apps = self.saved.apps;
        let recovered = match read(path) {
            Ok(source) => Config::recover(&source.unwrap_or_default(), apps),
            Err(reason) => Config::unreadable(&reason, apps),
        };
        self.file.locked = recovered.locked();
        self.file.problem = recovered.notice();
    }

    pub fn notice(&self) -> Option<Notice> {
        match (&self.file.refused, &self.file.problem) {
            (Some(detail), _) => Some(Notice::NotSaved(detail.clone())),
            (None, Some(detail)) => Some(Notice::Ignored(detail.clone())),
            (None, None) => None,
        }
    }

    pub fn locked(&self) -> bool {
        self.file.locked
    }

    pub fn repair(&mut self) -> Result<(), String> {
        let Some(path) = &self.config_path else {
            return Ok(());
        };
        let recovered = Config::repair(path, self.saved.apps)?;
        self.file = FileState {
            problem: recovered.notice(),
            locked: recovered.locked(),
            refused: None,
        };
        self.saved = recovered.config;
        Ok(())
    }

    pub fn keep_pause_in(&mut self, file: PathBuf) -> bool {
        self.pauses.keep_in(file, SystemTime::now())
    }

    pub fn with_text_replacing(mut self) -> Self {
        self.replacing = true;
        self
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
        self.saved.enabled && !self.paused() && !self.file.locked
    }

    pub fn shown_memory_pause(&self) -> Option<Pause> {
        self.saved
            .uses_memory()
            .then(|| self.pauses.shown_memory())
            .flatten()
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
            long_memory: self.saved.long_memory && !self.pauses.memory_paused(),
            source_calendar: self.saved.source_calendar && !self.pauses.memory_paused(),
            source_outlook: self.saved.source_outlook && !self.pauses.memory_paused(),
            source_thunderbird: self.saved.source_thunderbird && !self.pauses.memory_paused(),
            typo_fix: self.saved.typo_fix && self.spelling,
            expand_notes: self.saved.expand_notes && self.replacing,
            ..self.saved.clone()
        }
    }

    fn status(&self, model: &Model, skip: Option<SkipReason>) -> Status {
        Status {
            model: model.clone(),
            pause: self.shown_pause(),
            enabled: self.saved.enabled && !self.file.locked,
            skip,
            notice: self.notice(),
        }
    }

    pub fn status_line(&self, model: &Model, skip: Option<SkipReason>) -> String {
        self.status(model, skip).line()
    }

    pub fn status_summary(&self, model: &Model, skip: Option<SkipReason>) -> String {
        self.status(model, skip).summary()
    }

    pub fn why(&self, model: &Model, skip: Option<SkipReason>, raw_app: &str) -> Why {
        Why::of(&Quiet {
            status: &self.status(model, skip),
            app: &self.foreground_app(raw_app),
            raw_app,
            apps_mode: self.saved.apps_mode,
            trigger: self.saved.trigger_mode,
        })
    }

    pub fn foreground_app(&self, name: &str) -> ForegroundApp {
        ForegroundApp {
            name: self.saved.apps.display_name(name),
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
            _ if self.file.locked => "Pith stays paused until config.toml is fixed",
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
        self.file.refused = setting
            .persist(path, self.saved.apps)
            .err()
            .inspect(|error| log(&format!("settings not saved: {error}")));
        self.read_file();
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
    use std::time::Duration;

    use super::*;
    use crate::PauseSpan;

    fn preferences(config: Config) -> Preferences {
        Preferences::new(config, None, ModelPreset::Standard, true)
    }

    fn memory_on() -> Preferences {
        preferences(Config {
            long_memory: true,
            ..Config::default()
        })
    }

    fn at(minutes: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(minutes * 60)
    }

    #[test]
    fn pausing_memory_turns_off_saving_and_using_without_touching_the_saved_choice() {
        let mut prefs = memory_on();
        assert_eq!(prefs.shown_memory_pause(), None);
        assert!(prefs.effective().uses_memory());
        prefs
            .pauses
            .start_memory(PauseSpan::Minutes(30), (14, 20), at(0));
        assert_eq!(
            prefs.shown_memory_pause(),
            Some(Pause::Until("14:50".into()))
        );
        assert!(!prefs.effective().uses_memory());
        assert!(prefs.saved().long_memory);
        assert!(prefs.enabled());
        assert!(!prefs.paused());
        assert_eq!(prefs.shown_pause(), None);
    }

    #[test]
    fn a_memory_pause_ends_by_itself_and_memory_is_used_again() {
        let mut prefs = memory_on();
        prefs
            .pauses
            .start_memory(PauseSpan::Minutes(30), (14, 20), at(0));
        assert!(!prefs.pauses.expire(at(29)));
        assert!(!prefs.effective().uses_memory());
        assert!(prefs.pauses.expire(at(30)));
        assert!(prefs.effective().uses_memory());
        assert_eq!(prefs.shown_memory_pause(), None);
    }

    #[test]
    fn resuming_memory_early_uses_it_again() {
        let mut prefs = memory_on();
        prefs
            .pauses
            .start_memory(PauseSpan::UntilResumed, (14, 20), at(0));
        assert!(prefs.pauses.resume_memory());
        assert!(prefs.effective().uses_memory());
    }

    #[test]
    fn a_memory_pause_is_hidden_while_memory_is_off_but_holds_when_it_comes_back() {
        let mut prefs = preferences(Config::default());
        prefs
            .pauses
            .start_memory(PauseSpan::Minutes(30), (14, 20), at(0));
        assert_eq!(prefs.shown_memory_pause(), None);
        assert!(!prefs.effective().uses_memory());
        prefs.apply(&Setting::LongMemory(true));
        assert!(prefs.saved().uses_memory());
        assert!(!prefs.effective().uses_memory());
        assert_eq!(
            prefs.shown_memory_pause(),
            Some(Pause::Until("14:50".into()))
        );
        prefs.apply(&Setting::LongMemory(false));
        assert_eq!(prefs.shown_memory_pause(), None);
        assert!(prefs.pauses.expire(at(30)));
    }

    #[test]
    fn turning_pith_off_and_on_keeps_a_memory_pause_and_a_new_session_has_none() {
        let mut prefs = memory_on();
        prefs
            .pauses
            .start_memory(PauseSpan::UntilResumed, (14, 20), at(0));
        prefs.toggle();
        prefs.toggle();
        assert!(!prefs.effective().uses_memory());
        assert!(memory_on().effective().uses_memory());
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
        assert!(!preferences(Config::default()).saved().uses_memory());
        let remote = Config {
            long_memory: true,
            remote_url: Some("https://example.com/v1".into()),
            ..Config::default()
        };
        assert!(!preferences(remote).saved().uses_memory());
    }
}
