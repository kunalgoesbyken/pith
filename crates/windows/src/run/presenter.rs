use pith_core::{
    Config, Counts, KeyAction, MODEL_READY_NOTICE, Model, Preferences, Standing, TrayView, log,
    model_failed_notice,
};
use pith_infer::{Folders, downloaded, partly_downloaded};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsDialogMessageW, MSG};
use windows::core::w;

use super::stats::Records;
use super::{App, Options, Start};
use crate::field::foreground::Foreground;
use crate::onboarding::{Event as OnboardingEvent, Onboarding, Outcome};
use crate::settings::{
    AboutView, ConfigProblem, DictationView, MemoryView, ModelsView, Overview, PersonLine,
    SettingsWindow, SourcesView, StyleLine,
};
use crate::system::appearance::Appearance;
use crate::system::registry;
use crate::system::rival;
use crate::system::update::Update;
use crate::tray::{Tray, TrayEvent, TrayFace};
use crate::ui::confirm_warning;

const RUNNING_NOTICE: &str = "Pith is running in the tray";
const PREPARING_NOTICE: &str =
    "Pith is still getting its model ready. Open Settings, Model to see the progress or retry.";

pub struct Presenter {
    tray: Option<Tray>,
    settings: Option<SettingsWindow>,
    onboarding: Option<Onboarding>,
    foreground: Foreground,
    records: Records,
    pub standing: Standing,
    update: Update,
    appearance: Appearance,
    style: Vec<StyleLine>,
    about: AboutView,
    memory: MemoryView,
    sources: SourcesView,
    dictation: DictationView,
    people: Vec<PersonLine>,
    folders: Option<Folders>,
}

impl Presenter {
    pub fn new(config: &Config, options: &Options, appearance: Appearance) -> Self {
        let tray = if options.tray {
            Tray::create(config.enabled, &config.reach(), &appearance)
        } else {
            None
        };
        let onboarding = match &options.start {
            Start::Onboarding(marker) => {
                Onboarding::create(marker.clone(), false, &config.reach(), &config.keymap())
                    .map(|mut onboarding| {
                        onboarding.hide_from_capture(config.hide_from_capture);
                        onboarding.reveal();
                        onboarding
                    })
                    .map_err(|error| log(&format!("welcome window failed: {error}")))
                    .ok()
            }
            Start::Tray | Start::Home => None,
        };
        Self {
            tray,
            settings: None,
            onboarding,
            foreground: Foreground::default(),
            records: Records::open(options.data_dir.as_deref()),
            standing: Standing::new(),
            update: Update::default(),
            appearance,
            style: Vec::new(),
            about: AboutView::default(),
            memory: MemoryView::default(),
            sources: SourcesView::default(),
            dictation: DictationView::default(),
            people: Vec::new(),
            folders: options.folders(),
        }
    }

    pub fn hide_from_capture(&self, hidden: bool) {
        if let Some(onboarding) = &self.onboarding {
            onboarding.hide_from_capture(hidden);
        }
    }

    pub fn set_about(&mut self, about: AboutView) {
        self.about = about;
    }

    pub fn set_memory(&mut self, memory: MemoryView) {
        self.memory = memory;
    }

    pub fn set_sources(&mut self, sources: SourcesView) {
        self.sources = sources;
    }

    pub fn set_dictation(&mut self, dictation: DictationView) {
        self.dictation = dictation;
    }

    pub fn set_style(&mut self, style: Vec<StyleLine>, people: Vec<PersonLine>) {
        self.style = style;
        self.people = people;
    }

    pub fn recorded(&self) -> Counts {
        self.records.total()
    }

    pub fn set_appearance(&mut self, appearance: Appearance, prefs: &Preferences) {
        self.appearance = appearance;
        self.show_tray(self.standing.tray_view(prefs));
    }

    pub fn update(&self) -> &Update {
        &self.update
    }

    pub fn set_update(&mut self, update: Update) {
        self.update = update;
    }

    pub fn set_auto_paused(&self, apps: &[String]) {
        if let Some(tray) = &self.tray {
            tray.set_auto_paused(apps);
        }
    }

    pub fn onboard(&mut self, event: OnboardingEvent) {
        if let Some(onboarding) = &mut self.onboarding {
            onboarding.event(event);
        }
    }

    pub fn announce_model_ready(&self) {
        if self.onboarding.is_none() {
            self.notify(MODEL_READY_NOTICE);
        }
    }

    pub fn announce_model_failed(&mut self, error: &str) {
        if self.onboarding.is_none() && self.standing.is_new_failure(error) {
            self.notify(&model_failed_notice(error));
        }
    }

    pub fn notify(&self, text: &str) {
        if let Some(tray) = &self.tray {
            tray.balloon("Pith", text);
        }
    }

    pub fn onboard_tried(&self, action: KeyAction) {
        if let Some(onboarding) = &self.onboarding {
            onboarding.tried(action);
        }
    }

    pub fn practice_suggestion_wanted(&self) -> bool {
        self.onboarding
            .as_ref()
            .is_some_and(Onboarding::suggestion_wanted)
    }

    pub fn finish_onboarding(&mut self, prefs: &Preferences) -> bool {
        let Some(onboarding) = &mut self.onboarding else {
            return false;
        };
        match onboarding.poll() {
            Outcome::Pending => return false,
            Outcome::Retry => return true,
            Outcome::Finished | Outcome::Closed => {}
        }
        self.onboarding = None;
        let notice = if *self.standing.model() == Model::Ready {
            RUNNING_NOTICE
        } else {
            PREPARING_NOTICE
        };
        self.notify(notice);
        self.open_settings(prefs);
        false
    }

    pub fn handles_dialog(&self, message: &MSG) -> bool {
        let windows = [
            self.settings.as_ref().map(SettingsWindow::hwnd),
            self.onboarding
                .as_ref()
                .map(|window| window.controls().window),
        ];
        windows
            .into_iter()
            .flatten()
            .any(|window| unsafe { IsDialogMessageW(window, message) }.as_bool())
    }

    pub fn next_tray_event(&self) -> Option<TrayEvent> {
        self.tray.as_ref().and_then(Tray::poll)
    }

    pub fn poll(&mut self, prefs: &Preferences) {
        if self.tray.is_some() {
            if let Some(app) = self.foreground.poll() {
                self.standing.set_app(&app);
            }
            self.refresh(prefs);
        }
    }

    pub fn refresh(&self, prefs: &Preferences) {
        let view = self.standing.tray_view(prefs);
        self.show_settings(prefs, &view);
        self.show_tray(view);
    }

    pub fn refresh_settings(&self, prefs: &Preferences) {
        self.show_settings(prefs, &self.standing.tray_view(prefs));
    }

    fn show_settings(&self, prefs: &Preferences, view: &TrayView) {
        if let Some(window) = self.settings.as_ref().filter(|window| window.is_open()) {
            window.refresh(prefs.saved(), &self.overview(view.clone(), prefs));
        }
    }

    fn show_tray(&self, view: TrayView) {
        let Some(tray) = &self.tray else { return };
        tray.show(TrayFace {
            view,
            taskbar: self.appearance.taskbar,
            icon_px: self.appearance.icon_px,
            update: self.update.clone(),
        });
    }

    fn overview(&self, view: TrayView, prefs: &Preferences) -> Overview {
        let models = self
            .folders
            .as_ref()
            .map(|folders| folders.models(prefs.saved()));
        Overview {
            status: view.status,
            config_problem: prefs.notice().map(|notice| ConfigProblem {
                text: notice.line(),
                paused: prefs.locked(),
            }),
            stats: self.records.view(),
            pause: view.pause,
            app: view.foreground,
            start_with_windows: registry::start_with_windows(),
            style: self.style.clone(),
            about: self.about.clone(),
            memory: self.memory.clone(),
            sources: self.sources.clone(),
            dictation: self.dictation.clone(),
            models: ModelsView {
                downloaded: models.as_deref().map(downloaded).unwrap_or_default(),
                partial: models.as_deref().map(partly_downloaded).unwrap_or_default(),
                stage: self.standing.model().clone(),
                folder: models.unwrap_or_default(),
            },
            people: self.people.clone(),
        }
    }

    pub fn record_stats(&mut self, counts: Counts, prefs: &Preferences) {
        if self.records.record(counts) {
            self.refresh_settings(prefs);
        }
        self.records.flush_due();
    }

    pub fn reset_stats(&mut self, prefs: &Preferences) {
        self.records.reset();
        self.refresh_settings(prefs);
    }

    pub fn flush_stats(&mut self) {
        self.records.flush();
    }

    pub fn open_settings(&mut self, prefs: &Preferences) {
        if let Some(window) = self.settings.as_ref().filter(|window| window.is_open()) {
            window.show();
            window.set_rival(rival::detect());
            return;
        }
        match SettingsWindow::open(
            prefs.saved(),
            prefs.recommended(),
            &self.overview(self.standing.tray_view(prefs), prefs),
        ) {
            Ok(window) => {
                window.show();
                window.set_rival(rival::detect());
                self.settings = Some(window);
            }
            Err(error) => log(&format!("settings window failed: {error}")),
        }
    }

    pub fn close_settings(&mut self) {
        self.settings = None;
    }

    fn settings_owner(&self) -> Option<HWND> {
        self.settings.as_ref().map(SettingsWindow::hwnd)
    }

    pub fn confirm_delete(&self) -> bool {
        confirm_warning(
            self.settings_owner(),
            w!("Delete model and data"),
            w!(
                "Delete the downloaded model and the local data of Pith from this PC, then close Pith? Your settings are kept. The model downloads again the next time Pith starts."
            ),
        )
    }

    pub fn confirm_forget_about(&self) -> bool {
        confirm_warning(
            self.settings_owner(),
            w!("Forget what Pith knows about me"),
            w!("Forget every fact in About you? This cannot be undone."),
        )
    }

    pub fn confirm_forget_memory(&self) -> bool {
        confirm_warning(
            self.settings_owner(),
            w!("Forget my memory"),
            w!(
                "Forget everything Pith remembers from your writing and your windows? This cannot be undone."
            ),
        )
    }

    pub fn confirm_forget_style(&self) -> bool {
        confirm_warning(
            self.settings_owner(),
            w!("Forget my style"),
            w!("Forget every sentence Pith learned from you? This cannot be undone."),
        )
    }
}

impl App {
    pub(super) fn refresh(&self) {
        self.presenter.refresh(&self.prefs);
    }
}
