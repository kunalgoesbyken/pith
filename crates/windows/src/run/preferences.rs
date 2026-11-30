use std::time::SystemTime;

use pith_core::{Event, PauseSpan, Preferences, Setting};

use super::App;
use crate::onboarding::Event as OnboardingEvent;
use crate::system::clock::local_time;
use crate::system::power::Power;

pub(super) fn read_power(prefs: &mut Preferences) -> bool {
    prefs
        .pauses
        .set_battery_saver(Power::read() == Power::BatterySaver)
}

impl App {
    pub(super) fn sync(&mut self) {
        let config = self.prefs.effective();
        self.keyboard.rebind(&config.keymap());
        self.reader.set_config(&config);
        self.glance.set_config(&config);
        self.overlay.set_opacity(config.ghost_opacity);
        let enabled = config.enabled;
        self.dispatch(Event::SetConfig(config));
        self.keyboard.set_trigger(enabled);
        if self.prefs.release_model() {
            self.worker.unload();
        }
        self.refresh();
    }

    pub(super) fn change(&mut self, setting: Setting) {
        let before = self.prefs.saved().clone();
        self.prefs.apply(&setting);
        self.forget_blocked_style();
        self.forget_excluded_memory();
        if let Setting::GhostOpacity(_) = setting {
            self.overlay.set_opacity(self.prefs.saved().ghost_opacity);
            self.presenter.refresh_settings(&self.prefs);
            return;
        }
        self.sync();
        self.sync_meaning();
        if !before.same_backend(self.prefs.saved(), self.prefs.recommended()) {
            self.reload_model();
        }
    }

    pub(super) fn retry_model(&mut self) {
        if !self.presenter.standing.can_retry() {
            return;
        }
        self.presenter.onboard(OnboardingEvent::Retry);
        self.reload_model();
    }

    fn reload_model(&mut self) {
        self.presenter.standing.reload();
        self.worker.reload(self.prefs.saved().clone());
        self.refresh();
    }

    pub(super) fn toggle_memory_pause(&mut self) {
        self.prefs.memory_paused = !self.prefs.memory_paused;
        self.sync();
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
        let now = local_time();
        let clock = (u32::from(now.wHour), u32::from(now.wMinute));
        if self.prefs.toggle_app_pause(&app, clock, SystemTime::now()) {
            self.sync();
        }
    }

    pub(super) fn pause(&mut self, span: PauseSpan) {
        let now = local_time();
        let clock = (u32::from(now.wHour), u32::from(now.wMinute));
        self.prefs.pauses.start(span, clock, SystemTime::now());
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
