pub(crate) mod access;
pub(crate) mod catalog;
pub(crate) mod preset;
pub(crate) mod reach;
pub(crate) mod recover;
pub(crate) mod setting;
pub(crate) mod stored;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::apps::AppCatalog;
use crate::input::chord::{Chord, Key};
use crate::input::keybind::ensure_bindable;
use crate::input::keys::KeyAction;
use crate::sources::Kind;
use preset::ModelPreset;
use reach::{Reach, is_private_remote};
use stored::read;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_apps_extend_the_built_in_list_and_keep_dotted_names() {
        let config = Config {
            blocked_apps: vec!["slack".into(), "Foo.Bar.exe".into()],
            apps: &crate::apps::TESTED,
            ..Config::default()
        };
        for (app, blocked) in [
            ("slack.exe", true),
            ("KeePass", true),
            ("notepad", false),
            ("Foo.Bar", true),
            (r"C:\x\FOO.BAR.exe", true),
            ("Foo", false),
        ] {
            assert_eq!(config.is_blocked(app), blocked, "{app}");
        }
    }

    static ALIASED: AppCatalog = AppCatalog {
        secure: &[],
        terminal: &[],
        editor: &[],
        aliases: &[("msedge", "Edge")],
        ids: None,
    };

    fn unused_in(apps: &'static AppCatalog, listed: &[&str]) -> Config {
        Config {
            memory_unused_apps: listed.iter().map(|app| app.to_string()).collect(),
            apps,
            ..Config::default()
        }
    }

    #[test]
    fn memory_is_used_in_every_app_unless_that_app_is_listed() {
        for (listed, app, used) in [
            (vec![], "notepad", true),
            (vec!["Outlook"], "outlook", false),
            (vec!["Outlook"], "OUTLOOK.EXE", false),
            (
                vec!["Outlook"],
                r"C:\Program Files\Office\outlook.exe",
                false,
            ),
            (vec!["outlook.exe"], "Outlook", false),
            (vec!["Outlook"], "notepad", true),
            (vec!["Outlook"], "outlook-helper", true),
            (vec!["Outlook"], "out", true),
            (
                vec!["__proto__", "constructor", "toString"],
                "notepad",
                true,
            ),
            (vec!["__proto__"], "__proto__", false),
            (vec!["constructor"], "Constructor.exe", false),
            (vec!["msedge"], "Edge", false),
            (vec!["Edge"], "msedge.exe", false),
        ] {
            let config = unused_in(&ALIASED, &listed);
            assert_eq!(config.uses_memory_in(app), used, "{listed:?} {app}");
        }
    }

    #[test]
    fn the_use_list_refuses_empty_names_and_repeats_and_clears_every_spelling() {
        let mut config = unused_in(&ALIASED, &[]);
        for empty in ["", "  ", ".exe", r"C:\x\"] {
            assert!(!config.unuse_memory(empty), "{empty:?}");
        }
        assert!(config.memory_unused_apps.is_empty());
        assert!(config.unuse_memory(r"C:\Office\Outlook.exe"));
        assert!(!config.unuse_memory("outlook"));
        assert!(!config.unuse_memory("OUTLOOK.EXE"));
        assert_eq!(config.memory_unused_apps, ["Outlook"]);
        let mut spelled = unused_in(&ALIASED, &["Outlook", "outlook.exe", "notepad"]);
        assert!(!spelled.reuse_memory("slack"));
        assert!(spelled.reuse_memory("OUTLOOK"));
        assert_eq!(spelled.memory_unused_apps, ["notepad"]);
        assert!(!spelled.reuse_memory("outlook"));
    }

    #[test]
    fn the_use_list_and_the_remember_list_are_independent() {
        let mut config = Config {
            memory_skip_apps: vec!["chrome".into()],
            ..unused_in(&ALIASED, &["chrome"])
        };
        assert!(!config.remembers("chrome") && !config.uses_memory_in("chrome"));
        assert!(config.reuse_memory("chrome"));
        assert!(!config.remembers("chrome") && config.uses_memory_in("chrome"));
        assert!(config.unuse_memory("chrome"));
        assert!(config.unskip_memory("chrome"));
        assert!(config.remembers("chrome") && !config.uses_memory_in("chrome"));
    }

    #[test]
    fn an_old_config_without_the_use_list_loads_and_the_list_round_trips() {
        let old = Config::from_toml(
            "long_memory = true\nmemory_skip_apps = [\"chrome\"]",
            &AppCatalog::EMPTY,
        )
        .unwrap();
        assert!(old.memory_unused_apps.is_empty() && old.uses_memory_in("chrome"));
        let set = Config::from_toml(
            "memory_unused_apps = [\"Outlook\", \"msedge\"]",
            &AppCatalog::EMPTY,
        )
        .unwrap();
        assert_eq!(set.memory_unused_apps, ["Outlook", "msedge"]);
        let reloaded = Config::from_toml(&set.to_toml(), &AppCatalog::EMPTY).unwrap();
        assert_eq!(reloaded.memory_unused_apps, set.memory_unused_apps);
    }

    #[test]
    fn keys_are_parsed_once_replace_the_defaults_and_round_trip() {
        let defaults = Config::default().to_toml();
        for line in [
            "accept_keys = [\"Tab\"]",
            "\"Shift+Tab\",",
            "\"Ctrl+Right\",",
            "force_trigger_key = \"Ctrl+Shift+Space\"",
        ] {
            assert!(defaults.contains(line), "{line}\n{defaults}");
        }
        let custom = Config::from_toml(
            "accept_keys = [\" ctrl + J \", \"F9\"]
accept_word_keys = [\"alt+right\"]
force_trigger_key = \"ALT+shift+Space\"",
            &AppCatalog::EMPTY,
        )
        .unwrap();
        assert_eq!(
            custom.accept_keys,
            [Chord::parse("Ctrl+J").unwrap(), Chord::parse("F9").unwrap()]
        );
        assert_eq!(
            custom.accept_word_keys,
            [Chord::parse("Alt+Right").unwrap()]
        );
        let trigger = Chord::parse("Shift+Alt+Space").unwrap();
        assert_eq!(custom.force_trigger_key, trigger);
        let keymap = custom.keymap();
        assert_eq!(keymap.accept_all.len(), 2);
        assert_eq!(keymap.accept_word.len(), 1);
        assert_eq!(keymap.trigger, Some(trigger));
        assert_eq!(
            Config::from_toml(&custom.to_toml(), &AppCatalog::EMPTY).unwrap(),
            custom
        );
        let off = Config::from_toml("force_trigger = false", &AppCatalog::EMPTY).unwrap();
        assert_eq!(off.keymap().trigger, None);
    }

    #[test]
    fn validation_rejects_unsafe_or_broken_settings() {
        for (toml, ok) in [
            ("", true),
            ("model = \"small\"", true),
            ("model = \"standard\"", true),
            ("model = \"large\"", true),
            ("model = \"qwen3.5-0.8b\"", true),
            ("model = \"lfm2.5-350m\"", true),
            ("model = \"granite4-350m\"", true),
            ("model = \"lfm2.5-1.2b\"", true),
            ("model = \"qwen3.5-2b\"", true),
            ("model = \"Small\"", false),
            ("model = \"\"", false),
            ("model = 3", false),
            ("model = \"lite\"", false),
            ("model = \"huge\"", false),
            ("max_words = 0", false),
            ("debounce_ms = 99999999999", false),
            ("remote_url = \"\"", true),
            ("remote_url = \"https://example.com/v1\"", true),
            ("remote_url = \"http://127.0.0.1:8080\"", true),
            ("remote_url = \"http://[::1]:8080\"", true),
            ("remote_url = \"http://localhost\"", true),
            ("remote_url = \"http://192.168.1.5:8080\"", false),
            ("remote_url = \"http://localhost.evil.com\"", false),
            ("remote_url = 'http://evil.com\\@localhost'", false),
            ("remote_url = 'http://localhost\\.evil.com'", false),
            ("remote_url = \"http://localhost /v1\"", false),
            ("remote_url = \"https://\"", false),
            ("remote_url = \"https:///v1\"", false),
            ("remote_url = \"https://user@\"", false),
            ("remote_url = \"http://\"", false),
            ("threads = 8", true),
            ("threads = 100000", false),
            ("context_tokens = 4000000000", false),
            ("context_tokens = 8192", true),
            ("remote_url = \"http://127.0.0.1@evil.com\"", false),
            ("model_path = \"\"", true),
            ("model_path = \"Z:/missing/model.gguf\"", false),
            ("models_dir = \"\"", true),
            ("models_dir = \"D:/Pith models\"", true),
            ("models_dir = \"models\"", true),
            ("models_dir = 3", false),
            ("context_tokens = 32", false),
            ("min_first_word_logprob = nan", false),
            ("min_continue_logprob = nan", false),
            ("min_word_end_logprob = -inf", true),
            ("ghost_opacity = 35", true),
            ("ghost_opacity = 100", true),
            ("ghost_opacity = 9", false),
            ("ghost_opacity = 101", false),
            ("ghost_opacity = 0", false),
            ("typing_wpm = 1", true),
            ("typing_wpm = 500", true),
            ("typing_wpm = 0", false),
            ("typing_wpm = 501", false),
            ("accept_race_ms = 0", true),
            ("accept_race_ms = 1001", false),
            ("trigger_mode = \"manual\"", true),
            ("trigger_mode = \"manual\"\nforce_trigger = false", false),
            ("trigger_mode = \"sometimes\"", false),
            ("tab_accepts = \"phrase\"", true),
            ("tab_accepts = \"all\"", true),
            ("tab_accepts = \"word\"", false),
            ("tab_accepts = \"\"", false),
            ("reply_max_tokens = 200", true),
            ("reply_max_tokens = 0", false),
            ("reply_max_tokens = 1000", true),
            ("context_tokens = 100", true),
            ("accept_keys = [\"Right\", \"Tab\"]", true),
            ("accept_keys = []", true),
            ("accept_keys = [\"Tab\", \"Tab\"]", false),
            ("accept_keys = [\"Shift+Tab\"]", false),
            ("accept_keys = [\"Esc\"]", false),
            ("accept_keys = [\"a\"]", false),
            ("accept_keys = [\"Hyper+Tab\"]", false),
            ("accept_word_keys = [\"Tab\"]", false),
            (
                "accept_keys = [\"Right\"]\naccept_word_keys = [\"Tab\"]",
                true,
            ),
            ("force_trigger_key = \"Tab\"", false),
            ("force_trigger_key = \"Ctrl+Right\"", false),
            ("force_trigger = false\nforce_trigger_key = \"Tab\"", true),
            ("force_trigger_key = \"Ctrl+Alt+Space\"", false),
        ] {
            assert_eq!(
                Config::from_toml(toml, &AppCatalog::EMPTY).is_ok(),
                ok,
                "{toml}"
            );
        }
        assert_eq!(
            Config::from_toml("model_path = \"\"", &AppCatalog::EMPTY)
                .unwrap()
                .model_path,
            None
        );
        for (toml, expected) in [
            ("", None),
            ("models_dir = \"\"", None),
            ("models_dir = \"models\"", Some("models")),
            ("models_dir = \"D:/Pith models\"", Some("D:/Pith models")),
        ] {
            let loaded = Config::from_toml(toml, &AppCatalog::EMPTY).unwrap();
            assert_eq!(loaded.models_dir, expected.map(PathBuf::from), "{toml}");
        }
    }

    #[test]
    fn the_reply_budget_is_cut_to_the_model_context_and_old_small_contexts_still_load() {
        for (context, reply, expected) in [
            (1024, 80, 80),
            (128, 80, 64),
            (100, 80, 36),
            (80, 80, 16),
            (1024, 5000, 960),
        ] {
            let config = Config::from_toml(
                &format!(
                    "context_tokens = {context}
reply_max_tokens = {reply}"
                ),
                &AppCatalog::EMPTY,
            )
            .unwrap();
            assert_eq!(config.for_reply().max_tokens, expected, "{context} {reply}");
            assert!(config.for_reply().max_tokens >= config.max_tokens);
        }
    }

    #[test]
    fn invalid_key_names_are_config_errors() {
        for key in [
            "\"\"",
            "\" \"",
            "\"+\"",
            "\"Ctrl+\"",
            "\"Hyper+Tab\"",
            "\"Ctrl+Enter\"",
            "\"F25\"",
            "\"Ctrl+Alt+j\"",
            "\"j\"",
        ] {
            for toml in [
                format!("accept_keys = [{key}]"),
                format!("accept_keys = [\"Ctrl+k\", {key}]"),
                format!("accept_word_keys = [{key}]"),
                format!("force_trigger_key = {key}"),
            ] {
                assert!(
                    Config::from_toml(&toml, &AppCatalog::EMPTY).is_err(),
                    "{toml}"
                );
            }
        }
    }

    #[test]
    fn the_error_names_the_bad_key() {
        let error =
            Config::from_toml("accept_keys = [\"Hyper+Tab\"]", &AppCatalog::EMPTY).unwrap_err();
        assert!(error.contains("Hyper+Tab"), "{error}");
        assert!(error.contains("accept_keys"), "{error}");
        let error = Config::from_toml("force_trigger_key = \"Ctrl+\u{e9}\"", &AppCatalog::EMPTY)
            .unwrap_err();
        assert!(error.contains("force_trigger_key"), "{error}");
    }

    #[test]
    fn old_config_files_get_the_default_keys() {
        let old = Config::from_toml(
            "debounce_ms = 200
max_words = 4",
            &AppCatalog::EMPTY,
        )
        .unwrap();
        let keymap = old.keymap();
        let defaults = Config::default().keymap();
        assert_eq!(keymap, defaults);
        assert_eq!(old.trigger_mode, TriggerMode::Auto);
        assert_eq!(old.accept_race_ms, 150);
        assert_eq!(keymap.accept_all.len(), 1);
        assert_eq!(keymap.accept_word.len(), 2);
        assert!(keymap.trigger.is_some());
    }
}

const MIN_CONTEXT_HEADROOM: u32 = 64;
pub(crate) const MODEL_FILE_MISSING: &str = "model_path does not point to a file";
const DEFAULT_REPLY_TOKENS: usize = 80;
const LOOKBACK_WINDOWS: usize = 16;
const MAX_DEBOUNCE_MS: u64 = 5_000;
pub const MIN_GHOST_OPACITY: u8 = 10;
pub const MAX_GHOST_OPACITY: u8 = 100;
const MAX_ACCEPT_RACE_MS: u64 = 1_000;
const MAX_THREADS: usize = 256;
const MAX_TYPING_WPM: u32 = 500;
const MAX_CONTEXT_TOKENS: u32 = 16_384;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TriggerMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TabAccepts {
    #[default]
    Phrase,
    All,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InferenceRuntime {
    #[default]
    Cpu,
    Gpu,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keymap {
    pub tab_accepts: TabAccepts,
    pub accept_all: Vec<Chord>,
    pub accept_word: Vec<Chord>,
    pub trigger: Option<Chord>,
    pub toggle: Option<Chord>,
    pub tab_through: Option<Chord>,
    pub dictate: Option<Chord>,
    pub ask: Option<Chord>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub model: Option<ModelPreset>,
    pub model_path: Option<PathBuf>,
    pub models_dir: Option<PathBuf>,
    pub threads: usize,
    pub inference_runtime: InferenceRuntime,
    pub context_tokens: u32,
    pub idle_unload_secs: u64,
    pub pause_on_battery_saver: bool,
    pub debounce_ms: u64,
    pub max_tokens: usize,
    pub max_words: usize,
    pub reply_max_tokens: usize,
    #[serde(serialize_with = "shortest_decimal")]
    pub min_continue_logprob: f32,
    #[serde(serialize_with = "shortest_decimal")]
    pub min_first_word_logprob: f32,
    #[serde(serialize_with = "shortest_decimal")]
    pub min_word_end_logprob: f32,
    pub context_chars: usize,
    pub min_context_chars: usize,
    pub auto_pause_after: u32,
    pub smart_space: bool,
    pub typo_fix: bool,
    pub expand_notes: bool,
    pub trigger_mode: TriggerMode,
    pub tab_accepts: TabAccepts,
    pub accept_keys: Vec<Chord>,
    pub accept_word_keys: Vec<Chord>,
    pub accept_race_ms: u64,
    pub force_trigger: bool,
    pub force_trigger_key: Chord,
    pub toggle_key: Option<Chord>,
    pub tab_through_key: Option<Chord>,
    pub dictation: bool,
    pub dictate_key: Option<Chord>,
    pub ask: bool,
    pub ask_key: Option<Chord>,
    pub fact_check: bool,
    pub blocked_apps: Vec<String>,
    pub allowed_apps: Vec<String>,
    #[serde(skip)]
    pub apps: &'static AppCatalog,
    pub ghost_opacity: u8,
    pub hide_from_capture: bool,
    pub remote_url: Option<String>,
    pub remote_model: Option<String>,
    pub typing_wpm: u32,
    pub nearby_context: bool,
    pub nearby_tokens: u32,
    pub style_memory: bool,
    pub people_memory: bool,
    pub recent_work: bool,
    pub about_you: bool,
    pub long_memory: bool,
    pub memory_meaning: bool,
    pub source_calendar: bool,
    pub source_outlook: bool,
    pub source_thunderbird: bool,
    pub memory_skip_apps: Vec<String>,
    pub memory_unused_apps: Vec<String>,
    pub check_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            model: None,
            model_path: None,
            models_dir: None,
            threads: 0,
            context_tokens: 1024,
            inference_runtime: InferenceRuntime::Cpu,
            idle_unload_secs: 300,
            pause_on_battery_saver: true,
            debounce_ms: 120,
            max_tokens: 16,
            max_words: 6,
            reply_max_tokens: DEFAULT_REPLY_TOKENS,
            min_continue_logprob: -0.8,
            min_first_word_logprob: -1.0,
            min_word_end_logprob: -1.2,
            context_chars: 1200,
            min_context_chars: 12,
            auto_pause_after: 12,
            smart_space: false,
            typo_fix: true,
            expand_notes: true,
            trigger_mode: TriggerMode::Auto,
            tab_accepts: TabAccepts::default(),
            accept_keys: vec![Chord::plain(Key::Tab)],
            accept_word_keys: vec![
                Chord {
                    shift: true,
                    ..Chord::plain(Key::Tab)
                },
                Chord {
                    ctrl: true,
                    ..Chord::plain(Key::Right)
                },
            ],
            accept_race_ms: 150,
            force_trigger: true,
            force_trigger_key: Chord {
                ctrl: true,
                shift: true,
                ..Chord::plain(Key::Space)
            },
            toggle_key: None,
            tab_through_key: None,
            dictation: false,
            dictate_key: None,
            ask: false,
            ask_key: None,
            fact_check: false,
            blocked_apps: Vec::new(),
            allowed_apps: Vec::new(),
            apps: &AppCatalog::EMPTY,
            ghost_opacity: 50,
            hide_from_capture: true,
            remote_url: None,
            remote_model: None,
            typing_wpm: 40,
            nearby_context: true,
            nearby_tokens: 300,
            style_memory: false,
            people_memory: false,
            recent_work: false,
            about_you: false,
            long_memory: false,
            memory_meaning: false,
            source_calendar: false,
            source_outlook: false,
            source_thunderbird: false,
            memory_skip_apps: Vec::new(),
            memory_unused_apps: Vec::new(),
            check_updates: true,
        }
    }
}

fn shortest_decimal<S: serde::Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    match value.to_string().parse::<f64>() {
        Ok(decimal) => serializer.serialize_f64(decimal),
        Err(_) => serializer.serialize_f32(*value),
    }
}

impl Config {
    pub const SUGGESTED_DICTATE_KEY: Chord = Chord {
        ctrl: true,
        shift: true,
        ..Chord::plain(Key::Function(9))
    };

    pub const SUGGESTED_ASK_KEY: Chord = Chord {
        ctrl: true,
        shift: true,
        ..Chord::plain(Key::Function(7))
    };

    pub fn from_toml(source: &str, apps: &'static AppCatalog) -> Result<Self, String> {
        Self::parsed(source, apps)?.ensure_model_file()
    }

    pub(crate) fn parsed(source: &str, apps: &'static AppCatalog) -> Result<Self, String> {
        let config = toml_edit::de::from_str::<Self>(source).map_err(|e| e.to_string())?;
        Self { apps, ..config }.valid()
    }

    pub fn with_apps(apps: &'static AppCatalog) -> Self {
        Self {
            apps,
            ..Self::default()
        }
    }

    pub fn peek(path: &Path, apps: &'static AppCatalog) -> Result<Self, String> {
        match read(path)? {
            Some(source) => Self::from_toml(&source, apps),
            None => Ok(Self::with_apps(apps)),
        }
    }

    pub fn to_toml(&self) -> String {
        toml_edit::ser::to_string_pretty(self).unwrap_or_default()
    }

    pub fn keymap(&self) -> Keymap {
        Keymap {
            tab_accepts: self.tab_accepts,
            accept_all: self.accept_keys.clone(),
            accept_word: self.accept_word_keys.clone(),
            trigger: self.force_trigger.then_some(self.force_trigger_key),
            toggle: self.toggle_key,
            tab_through: self.tab_through_key,
            dictate: self.dictate_key,
            ask: self.ask_key,
        }
    }

    fn ensure_keys(&self) -> Result<(), String> {
        if self.trigger_mode == TriggerMode::Manual && !self.force_trigger {
            return Err("Suggest now needs a key while Pith only suggests when you ask.".into());
        }
        for action in KeyAction::REBINDABLE {
            for chord in (0..).map_while(|slot| self.chord(action, slot)) {
                ensure_bindable(action, Some(chord))?;
            }
        }
        let keymap = self.keymap();
        let mut taken = vec![Chord::ESCAPE];
        for chord in keymap
            .accept_all
            .iter()
            .chain(&keymap.accept_word)
            .chain(&keymap.trigger)
            .chain(&keymap.toggle)
            .chain(&keymap.tab_through)
            .chain(&keymap.dictate)
            .chain(&keymap.ask)
        {
            if taken.contains(chord) {
                return Err(format!(
                    "{} is already used by another shortcut.",
                    chord.label()
                ));
            }
            taken.push(*chord);
        }
        Ok(())
    }

    pub fn validate(self) -> Result<Self, String> {
        self.valid()?.ensure_model_file()
    }

    pub(crate) fn ensure_model_file(self) -> Result<Self, String> {
        match self.model_path.as_deref() {
            Some(path) if !path.is_file() => Err(MODEL_FILE_MISSING.into()),
            _ => Ok(self),
        }
    }

    pub(crate) fn valid(mut self) -> Result<Self, String> {
        self.ensure_keys()?;
        let blocked = &self.blocked_apps;
        self.allowed_apps = self
            .apps
            .allowable_among(&self.allowed_apps)
            .into_iter()
            .filter(|app| !blocked.iter().any(|name| self.apps.same_app(name, app)))
            .collect();
        self.model_path = self.model_path.filter(|p| !p.as_os_str().is_empty());
        self.models_dir = self.models_dir.filter(|p| !p.as_os_str().is_empty());
        self.nearby_tokens = self.nearby_tokens.min(self.context_tokens / 2);
        self.remote_url = self
            .remote_url
            .map(|u| u.trim().trim_end_matches('/').to_string())
            .filter(|u| !u.is_empty());
        let rules: Vec<(bool, Cow<str>)> = vec![
            (self.max_words >= 1, "max_words must be at least 1".into()),
            (self.max_tokens >= 1, "max_tokens must be at least 1".into()),
            (
                self.reply_max_tokens >= 1,
                "reply_max_tokens must be at least 1".into(),
            ),
            (self.context_chars >= 1, "context_chars must be at least 1".into()),
            (
                self.context_tokens as usize >= self.max_tokens + MIN_CONTEXT_HEADROOM as usize,
                format!("context_tokens must exceed max_tokens by at least {MIN_CONTEXT_HEADROOM}").into(),
            ),
            (
                !self.min_continue_logprob.is_nan()
                    && !self.min_first_word_logprob.is_nan()
                    && !self.min_word_end_logprob.is_nan(),
                "logprob thresholds must be numbers".into(),
            ),
            (self.threads <= MAX_THREADS, format!("threads must be at most {MAX_THREADS}").into()),
            (
                self.context_tokens <= MAX_CONTEXT_TOKENS,
                format!("context_tokens must be at most {MAX_CONTEXT_TOKENS}").into(),
            ),
            (
                self.debounce_ms <= MAX_DEBOUNCE_MS,
                format!("debounce_ms must be at most {MAX_DEBOUNCE_MS}").into(),
            ),
            (
                (MIN_GHOST_OPACITY..=MAX_GHOST_OPACITY).contains(&self.ghost_opacity),
                format!("ghost_opacity must be a percentage from {MIN_GHOST_OPACITY} to {MAX_GHOST_OPACITY}").into(),
            ),
            (
                self.accept_race_ms <= MAX_ACCEPT_RACE_MS,
                format!("accept_race_ms must be at most {MAX_ACCEPT_RACE_MS}").into(),
            ),
            (
                self.remote_url.as_deref().is_none_or(is_private_remote),
                "remote_url must use https, or http to this computer".into(),
            ),
            (
                (1..=MAX_TYPING_WPM).contains(&self.typing_wpm),
                format!("typing_wpm must be from 1 to {MAX_TYPING_WPM}").into(),
            ),
        ];
        match rules.into_iter().find(|(ok, _)| !ok) {
            Some((_, message)) => Err(message.into_owned()),
            None => Ok(self),
        }
    }

    pub fn resolved_threads(&self, available: usize) -> usize {
        if self.threads > 0 {
            self.threads
        } else {
            (available / 2).clamp(1, 4)
        }
    }

    pub fn reply_tokens(&self) -> usize {
        let room = (self.context_tokens as usize).saturating_sub(MIN_CONTEXT_HEADROOM as usize);
        self.reply_max_tokens.min(room)
    }

    pub fn for_reply(&self) -> Self {
        let tokens = self.reply_tokens();
        Self {
            max_tokens: tokens,
            max_words: tokens,
            min_continue_logprob: f32::NEG_INFINITY,
            ..self.clone()
        }
    }

    pub fn can_reply(&self) -> bool {
        self.uses_nearby() && self.remote_url.is_none()
    }

    pub fn uses_nearby(&self) -> bool {
        self.local(self.nearby_context)
    }

    pub fn uses_style(&self) -> bool {
        self.local(self.style_memory)
    }

    pub fn uses_title(&self) -> bool {
        self.local(true)
    }

    fn local(&self, on: bool) -> bool {
        self.enabled && on && self.reach() == Reach::ThisPc
    }

    pub fn uses_people(&self) -> bool {
        self.local(self.people_memory) && self.uses_style()
    }

    pub fn uses_recent(&self) -> bool {
        self.local(self.recent_work)
    }

    pub fn uses_about(&self) -> bool {
        self.local(self.about_you)
    }

    pub fn uses_ask(&self) -> bool {
        self.local(self.ask)
    }

    pub fn uses_fact_check(&self) -> bool {
        self.local(self.fact_check)
    }

    pub fn uses_memory(&self) -> bool {
        self.local(self.long_memory)
    }

    pub fn uses_source(&self, kind: Kind) -> bool {
        self.local(match kind {
            Kind::Calendar => self.source_calendar,
            Kind::Outlook => self.source_outlook,
            Kind::Thunderbird => self.source_thunderbird,
        })
    }

    pub fn uses_sources(&self) -> bool {
        Kind::ALL.into_iter().any(|kind| self.uses_source(kind))
    }

    pub fn uses_recall(&self) -> bool {
        self.uses_recent() || self.uses_about() || self.uses_memory() || self.uses_sources()
    }

    pub fn uses_dictation(&self) -> bool {
        self.dictation
    }

    pub fn uses_meaning(&self) -> bool {
        self.uses_memory() && self.memory_meaning
    }

    pub fn preset(&self, recommended: ModelPreset) -> ModelPreset {
        self.model.unwrap_or(recommended)
    }

    pub fn lookback_chars(&self) -> usize {
        self.context_chars.saturating_mul(LOOKBACK_WINDOWS)
    }
}
