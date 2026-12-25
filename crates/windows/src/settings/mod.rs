mod accessible;
mod action;
mod controls;
mod layout;
mod messages;
mod model;
mod page;
mod pages;
mod picker;
mod recorder;
mod scrollbar;
mod slider;
#[cfg(test)]
mod tests;
mod view;
mod window;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use pith_core::{
    Config, Counts, ForegroundApp, HISTORY_DAYS, InferenceRuntime, MemoryKind, Model as ModelStage,
    ModelPreset, Pause, Setting, SourceKind, Transfer, TrayCommand, WaitingItem, Why,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, IsIconic, IsWindow, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};

use crate::host::rival::Rival;
use crate::overlay::set_capture_exclusion;

pub use page::Page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatsView {
    pub today: Counts,
    pub total: Counts,
    pub days: [u64; HISTORY_DAYS],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyleLine {
    pub app: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AboutView {
    pub lines: Vec<String>,
    pub noticed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MeaningView {
    #[default]
    Off,
    Downloading(Transfer),
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DictationView {
    #[default]
    Off,
    Downloading(Transfer),
    Loading,
    Ready,
    KeyInUse,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryLine {
    pub kind: MemoryKind,
    pub text: String,
    pub app: String,
    pub title: String,
    pub when: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryView {
    pub lines: Arc<Vec<MemoryLine>>,
    pub meaning: MeaningView,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLine {
    pub kind: SourceKind,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourcesView {
    pub lines: Vec<SourceLine>,
    pub calendar: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonLine {
    pub key: String,
    pub name: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelsView {
    pub downloaded: Vec<ModelPreset>,
    pub partial: Vec<ModelPreset>,
    pub stage: ModelStage,
    pub local_runtime: Option<InferenceRuntime>,
    pub folder: PathBuf,
}

impl Default for ModelsView {
    fn default() -> Self {
        Self {
            downloaded: Vec::new(),
            partial: Vec::new(),
            stage: ModelStage::Loading,
            local_runtime: None,
            folder: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigProblem {
    pub text: String,
    pub paused: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub status: String,
    pub config_problem: Option<ConfigProblem>,
    pub stats: StatsView,
    pub pause: Option<Pause>,
    pub app: Option<ForegroundApp>,
    pub why: Option<Why>,
    pub auto_paused: Vec<String>,
    pub start_with_windows: bool,
    pub style: Vec<StyleLine>,
    pub about: AboutView,
    pub memory: MemoryView,
    pub sources: SourcesView,
    pub waiting: Vec<WaitingItem>,
    pub dictation: DictationView,
    pub models: ModelsView,
    pub people: Vec<PersonLine>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgetSpan {
    Hour,
    Today,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiEvent {
    Apply(Setting),
    Command(TrayCommand),
    OpenDataFolder,
    OpenConfigFile,
    RepairConfig,
    OpenModelsFolder,
    CopyDiagnostics,
    ReportProblem,
    DeleteData,
    DeleteModel(ModelPreset),
    StartWithWindows(bool),
    ResetStats,
    ForgetSentence { app: String, text: String },
    ForgetPerson { key: String },
    ForgetStyle,
    SaveAbout(String),
    AddAbout(Vec<String>),
    ForgetAbout,
    KeepNoticed(String),
    DropNoticed(String),
    ForgetMemory(String),
    ClearWaiting(String),
    ForgetMemories(Vec<String>),
    ForgetWindow { app: String, title: String },
    ForgetLast(ForgetSpan),
    ForgetAllMemory,
    ExportMemory(PathBuf),
    ImportMemory(PathBuf),
    RetryMeaning,
    SetCalendar(String),
    ForgetSource(SourceKind),
    RefreshSources,
    RetryDictation,
    OpenTypingSettings,
    Closed,
}

thread_local! {
    static EVENTS: RefCell<Vec<UiEvent>> = const { RefCell::new(Vec::new()) };
}

pub fn take_events() -> Vec<UiEvent> {
    EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}

fn emit(event: UiEvent) {
    EVENTS.with(|events| events.borrow_mut().push(event));
}

pub struct SettingsWindow {
    hwnd: HWND,
    hidden_from_capture: Cell<bool>,
}

impl SettingsWindow {
    pub fn open(
        config: &Config,
        recommended: ModelPreset,
        overview: &Overview,
    ) -> windows::core::Result<Self> {
        let hwnd = window::create(config, recommended, overview)?;
        let hidden =
            set_capture_exclusion(hwnd, config.hide_from_capture) && config.hide_from_capture;
        Ok(Self {
            hwnd,
            hidden_from_capture: Cell::new(hidden),
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_open(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd)).as_bool() }
    }

    pub fn show(&self) {
        let command = if unsafe { IsIconic(self.hwnd) }.as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        unsafe {
            let _ = ShowWindow(self.hwnd, command);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    #[doc(hidden)]
    pub fn show_page(&self, page: Page) {
        if model::update(|model| model.go(page)).is_some() {
            window::relayout(self.hwnd);
        }
    }

    pub fn set_rival(&self, rival: Option<Rival>) {
        if model::update(|model| model.rival = rival).is_some() {
            window::relayout(self.hwnd);
        }
    }

    pub fn refresh(&self, config: &Config, overview: &Overview) {
        if self.hidden_from_capture.get() != config.hide_from_capture
            && set_capture_exclusion(self.hwnd, config.hide_from_capture)
        {
            self.hidden_from_capture.set(config.hide_from_capture);
        }
        let changed = model::update(|model| model.refresh(config, overview));
        if changed == Some(true) {
            window::relayout(self.hwnd);
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        if self.is_open() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
