use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pith_core::{
    Config, Counts, InferenceRuntime, KeyAction, MODEL_READY_NOTICE, ModelPreset, Preferences,
    Standing, TrayView, WaitingItem, log, model_failed_notice,
};
use pith_infer::{Folders, downloaded, partly_downloaded};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{IsDialogMessageW, MSG};

use super::stats::Records;
use super::{App, Options, Start};
use crate::field::foreground::Foreground;
use crate::host::appearance::Appearance;
use crate::host::registry;
use crate::host::rival;
use crate::onboarding::{Event as OnboardingEvent, Onboarding, Outcome};
use crate::settings::{
    AboutView, ConfigProblem, DictationView, MemoryView, ModelsView, Overview, PersonLine,
    SettingsWindow, SourcesView, StyleLine,
};
use crate::tray::update::Update;
use crate::tray::{Tray, TrayEvent, TrayFace};

const DISK_FRESH: Duration = Duration::from_secs(2);
const AUTOSTART_ASKED: &str = "autostart-asked";
const AUTOSTART_NOTICE: &str = "Pith does not start when you sign in, so it is gone after a restart. Turn on Start with Windows in Settings, General, if you want it back each time.";

#[derive(Clone)]
struct Disk {
    folder: Option<PathBuf>,
    downloaded: Vec<ModelPreset>,
    partial: Vec<ModelPreset>,
    start_with_windows: bool,
    read_at: Instant,
}

pub enum Wanted {
    Retry,
    File(PathBuf),
}

pub struct Presenter {
    tray: Option<Tray>,
    settings: Option<SettingsWindow>,
    onboarding: Option<Onboarding>,
    foreground: Foreground,
    records: Records,
    pub standing: Standing,
    pub(super) local_runtime: Option<InferenceRuntime>,
    update: Update,
    appearance: Appearance,
    style: Vec<StyleLine>,
    about: AboutView,
    memory: MemoryView,
    sources: SourcesView,
    waiting: Vec<WaitingItem>,
    dictation: DictationView,
    people: Vec<PersonLine>,
    folders: Option<Folders>,
    disk: RefCell<Option<Disk>>,
    autostart_asked: Option<PathBuf>,
    installed: bool,
    auto_paused: RefCell<Vec<String>>,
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
                        if options.updater.is_some() {
                            onboarding.offer_start(true);
                        }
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
            local_runtime: None,
            update: Update::default(),
            appearance,
            style: Vec::new(),
            about: AboutView::default(),
            memory: MemoryView::default(),
            sources: SourcesView::default(),
            waiting: Vec::new(),
            dictation: DictationView::default(),
            people: Vec::new(),
            folders: options.folders(),
            disk: RefCell::new(None),
            autostart_asked: options
                .data_dir
                .as_ref()
                .map(|dir| dir.join(AUTOSTART_ASKED)),
            installed: options.updater.is_some(),
            auto_paused: RefCell::new(Vec::new()),
        }
    }

    fn remember_autostart_asked(&self) {
        let Some(marker) = &self.autostart_asked else {
            return;
        };
        if let Some(parent) = marker.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::write(marker, "asked") {
            log(&format!("start with Windows choice not saved: {error}"));
        }
    }

    pub fn choose_autostart(&self, enabled: bool) {
        if let Err(error) = registry::set_start_with_windows(enabled) {
            log(&format!("start with Windows not changed: {error}"));
        }
        self.remember_autostart_asked();
        self.forget_disk();
    }

    pub fn remind_autostart(&self) {
        let unasked = self
            .autostart_asked
            .as_ref()
            .is_some_and(|marker| !marker.exists());
        if self.installed && self.onboarding.is_none() && unasked && !registry::start_with_windows()
        {
            self.notify(AUTOSTART_NOTICE);
            self.remember_autostart_asked();
        }
    }

    pub fn forget_disk(&self) {
        self.disk.borrow_mut().take();
    }

    fn on_disk(&self, folder: Option<&Path>) -> Disk {
        let mut cached = self.disk.borrow_mut();
        if let Some(disk) = cached
            .as_ref()
            .filter(|disk| disk.folder.as_deref() == folder && disk.read_at.elapsed() < DISK_FRESH)
        {
            return disk.clone();
        }
        let fresh = Disk {
            folder: folder.map(Path::to_path_buf),
            downloaded: folder.map(downloaded).unwrap_or_default(),
            partial: folder.map(partly_downloaded).unwrap_or_default(),
            start_with_windows: registry::start_with_windows(),
            read_at: Instant::now(),
        };
        *cached = Some(fresh.clone());
        fresh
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

    pub fn set_waiting(&mut self, waiting: Vec<WaitingItem>) {
        self.standing.set_waiting(waiting.len());
        self.waiting = waiting;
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
        self.show_tray(self.standing.tray_view(prefs), prefs);
    }

    pub fn update(&self) -> &Update {
        &self.update
    }

    pub fn set_update(&mut self, update: Update) {
        self.update = update;
    }

    pub fn set_auto_paused(&self, apps: &[String]) {
        *self.auto_paused.borrow_mut() = apps.to_vec();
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
        log(&format!("notice: {text}"));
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

    pub fn finish_onboarding(&mut self, prefs: &Preferences) -> Option<Wanted> {
        let onboarding = self.onboarding.as_mut()?;
        let outcome = onboarding.poll();
        match outcome {
            Outcome::Pending => return None,
            Outcome::Retry => return Some(Wanted::Retry),
            Outcome::UseFile(file) => return Some(Wanted::File(file)),
            Outcome::Finished | Outcome::Closed => {}
        }
        let chosen = onboarding
            .start_choice()
            .filter(|_| outcome == Outcome::Finished);
        self.onboarding = None;
        if let Some(enabled) = chosen {
            self.choose_autostart(enabled);
        }
        self.notify(self.standing.model().welcome_closed_notice());
        self.open_settings(prefs);
        None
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

    pub fn foreground_title(&self) -> Option<String> {
        self.foreground.title()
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
        self.show_tray(view, prefs);
    }

    pub fn refresh_settings(&self, prefs: &Preferences) {
        self.show_settings(prefs, &self.standing.tray_view(prefs));
    }

    fn show_settings(&self, prefs: &Preferences, view: &TrayView) {
        if let Some(window) = self.settings.as_ref().filter(|window| window.is_open()) {
            window.refresh(prefs.saved(), &self.overview(view.clone(), prefs));
        }
    }

    fn show_tray(&self, view: TrayView, prefs: &Preferences) {
        let Some(tray) = &self.tray else { return };
        tray.show(TrayFace {
            view,
            taskbar: self.appearance.taskbar,
            icon_px: self.appearance.icon_px,
            update: self.update.clone(),
            hide_detail: prefs.saved().hide_from_capture,
        });
    }

    fn overview(&self, view: TrayView, prefs: &Preferences) -> Overview {
        let models = self
            .folders
            .as_ref()
            .map(|folders| folders.models(prefs.saved()));
        let disk = self.on_disk(models.as_deref());
        Overview {
            status: view.status,
            config_problem: prefs.notice().map(|notice| ConfigProblem {
                text: notice.line(),
                paused: prefs.locked(),
            }),
            stats: self.records.view(),
            pause: view.pause,
            app: view.foreground,
            why: view.why,
            auto_paused: self.auto_paused.borrow().clone(),
            start_with_windows: disk.start_with_windows,
            style: self.style.clone(),
            about: self.about.clone(),
            memory: self.memory.clone(),
            sources: self.sources.clone(),
            waiting: self.waiting.clone(),
            dictation: self.dictation.clone(),
            models: ModelsView {
                downloaded: disk.downloaded,
                partial: disk.partial,
                stage: self.standing.model().clone(),
                local_runtime: self.local_runtime,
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

    pub(super) fn settings_owner(&self) -> Option<HWND> {
        self.settings.as_ref().map(SettingsWindow::hwnd)
    }
}

impl App {
    pub(super) fn refresh(&self) {
        self.presenter.refresh(&self.prefs);
    }
}
