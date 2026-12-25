use std::path::{Path, PathBuf};

use super::access::AppText;
use super::patch::{patch, read};
use super::{CONFIG_FILE, MAX_GHOST_OPACITY, MAX_PRIVATE_TITLES, MIN_GHOST_OPACITY};
use crate::files::{exclusive, write_atomically_held};
use crate::input::keybind::ensure_bindable;
use crate::sources::Kind;
use crate::{
    AppCatalog, AppsMode, Chord, Config, InferenceRuntime, KeyAction, ModelPreset, TabAccepts,
    TriggerMode,
};

pub const IDLE_UNLOAD_CHOICES: [u64; 4] = [60, 300, 900, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggestions {
    Fewer,
    Normal,
    More,
}

impl Suggestions {
    pub const ALL: [Self; 3] = [Self::Fewer, Self::Normal, Self::More];

    fn thresholds(self) -> (f32, f32, usize) {
        match self {
            Self::Fewer => (-0.2, -0.4, 24),
            Self::Normal => Self::current(&Config::default()),
            Self::More => (-1.5, -1.5, 6),
        }
    }

    fn current(config: &Config) -> (f32, f32, usize) {
        (
            config.min_first_word_logprob,
            config.min_word_end_logprob,
            config.min_context_chars,
        )
    }

    pub fn apply(self, config: &mut Config) {
        (
            config.min_first_word_logprob,
            config.min_word_end_logprob,
            config.min_context_chars,
        ) = self.thresholds();
    }

    pub fn of(config: &Config) -> Option<Self> {
        let current = Self::current(config);
        Self::ALL
            .into_iter()
            .find(|level| level.thresholds() == current)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Short,
    Normal,
    Long,
}

impl Length {
    pub const ALL: [Self; 3] = [Self::Short, Self::Normal, Self::Long];

    fn words(self) -> usize {
        match self {
            Self::Short => 3,
            Self::Normal => Config::default().max_words,
            Self::Long => 10,
        }
    }

    fn tokens(self) -> usize {
        let defaults = Config::default();
        (self.words() * defaults.max_tokens).div_ceil(defaults.max_words)
    }

    pub fn apply(self, config: &mut Config) {
        config.max_words = self.words();
        config.max_tokens = self.tokens();
    }

    pub fn of(config: &Config) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|length| length.words() == config.max_words)
    }
}

pub fn clamp_opacity(percent: u8) -> u8 {
    percent.clamp(MIN_GHOST_OPACITY, MAX_GHOST_OPACITY)
}

pub fn thread_choices(cores: usize) -> Vec<usize> {
    let doubling = std::iter::successors(Some(1usize), |threads| threads.checked_mul(2));
    std::iter::once(0)
        .chain(doubling.take_while(|threads| *threads <= cores))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Enabled(bool),
    TypoFix(bool),
    ExpandNotes(bool),
    NearbyContext(bool),
    StyleMemory(bool),
    PeopleMemory(bool),
    RecentWork(bool),
    AboutYou(bool),
    Ask(bool),
    FactCheck(bool),
    LongMemory(bool),
    MemoryMeaning(bool),
    Source(Kind, bool),
    Waiting(bool),
    Dictation(bool),
    MemorySkip(String),
    MemoryUnskip(String),
    MemoryUnuse(String),
    MemoryReuse(String),
    AppText(String, AppText),
    HideTitle(String),
    ShowTitle(String),
    CheckUpdates(bool),
    Suggestions(Suggestions),
    Length(Length),
    GhostOpacity(u8),
    HideFromCapture(bool),
    TriggerMode(TriggerMode),
    TabAccepts(TabAccepts),
    SmartSpace(bool),
    AutoPause(bool),
    Bind(KeyAction, usize, Option<Chord>),
    DefaultKeys,
    Model(ModelPreset),
    ModelPath(Option<PathBuf>),
    ModelsDir(Option<PathBuf>),
    IdleUnload(u64),
    BatterySaver(bool),
    Threads(usize),
    InferenceRuntime(InferenceRuntime),
    Block(String),
    Unblock(String),
    Allow(String),
    Disallow(String),
    AppsMode(AppsMode),
    TypoSkip(String),
    TypoUnskip(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Backend<'a> {
    Remote {
        url: &'a str,
        model: Option<&'a str>,
    },
    File(&'a Path),
    Preset(ModelPreset),
}

impl Setting {
    pub fn apply(&self, config: &mut Config) {
        match self {
            Self::Enabled(enabled) => config.enabled = *enabled,
            Self::TypoFix(on) => config.typo_fix = *on,
            Self::ExpandNotes(on) => config.expand_notes = *on,
            Self::NearbyContext(on) => config.nearby_context = *on,
            Self::StyleMemory(on) => config.style_memory = *on,
            Self::PeopleMemory(on) => config.people_memory = *on,
            Self::RecentWork(on) => config.recent_work = *on,
            Self::AboutYou(on) => config.about_you = *on,
            Self::Ask(on) => {
                config.ask = *on;
                if *on && config.ask_key.is_none() {
                    config.ask_key = Some(Config::SUGGESTED_ASK_KEY);
                }
            }
            Self::FactCheck(on) => config.fact_check = *on,
            Self::LongMemory(on) => config.long_memory = *on,
            Self::MemoryMeaning(on) => config.memory_meaning = *on,
            Self::Source(kind, on) => match kind {
                Kind::Calendar => config.source_calendar = *on,
                Kind::Outlook => config.source_outlook = *on,
                Kind::Thunderbird => config.source_thunderbird = *on,
            },
            Self::Waiting(on) => config.waiting = *on,
            Self::Dictation(on) => {
                config.dictation = *on;
                if *on && config.dictate_key.is_none() {
                    config.dictate_key = Some(Config::SUGGESTED_DICTATE_KEY);
                }
            }
            Self::MemorySkip(app) => {
                config.skip_memory(app);
            }
            Self::MemoryUnskip(app) => {
                config.unskip_memory(app);
            }
            Self::MemoryUnuse(app) => {
                config.unuse_memory(app);
            }
            Self::MemoryReuse(app) => {
                config.reuse_memory(app);
            }
            Self::AppText(app, level) => {
                config.set_app_text(app, *level);
            }
            Self::HideTitle(word) => {
                config.hide_title(word);
            }
            Self::ShowTitle(word) => {
                config.show_title(word);
            }
            Self::CheckUpdates(on) => config.check_updates = *on,
            Self::Suggestions(level) => level.apply(config),
            Self::Length(length) => length.apply(config),
            Self::GhostOpacity(percent) => config.ghost_opacity = clamp_opacity(*percent),
            Self::HideFromCapture(on) => config.hide_from_capture = *on,
            Self::TriggerMode(mode) => {
                config.trigger_mode = *mode;
                config.force_trigger |= *mode == TriggerMode::Manual;
            }
            Self::TabAccepts(span) => config.tab_accepts = *span,
            Self::SmartSpace(on) => config.smart_space = *on,
            Self::AutoPause(on) => match (*on, config.auto_pause_after) {
                (false, _) => config.auto_pause_after = 0,
                (true, 0) => config.auto_pause_after = Config::default().auto_pause_after,
                (true, _) => {}
            },
            Self::Bind(action, slot, chord) => config.set_chord(*action, *slot, *chord),
            Self::DefaultKeys => *config = config.default_keys(),
            Self::Model(preset) => config.model = Some(*preset),
            Self::ModelPath(path) => config.model_path.clone_from(path),
            Self::ModelsDir(path) => config.models_dir.clone_from(path),
            Self::IdleUnload(seconds) => config.idle_unload_secs = *seconds,
            Self::BatterySaver(on) => config.pause_on_battery_saver = *on,
            Self::Threads(threads) => config.threads = *threads,
            Self::InferenceRuntime(runtime) => config.inference_runtime = *runtime,
            Self::Block(app) => {
                config.block_app(app);
            }
            Self::Unblock(app) => {
                config.unblock_app(app);
            }
            Self::Allow(app) => {
                config.allow_app(app);
            }
            Self::Disallow(app) => {
                config.disallow_app(app);
            }
            Self::AppsMode(mode) => config.apps_mode = *mode,
            Self::TypoSkip(word) => {
                config.skip_typo(word);
            }
            Self::TypoUnskip(word) => {
                config.unskip_typo(word);
            }
        }
    }

    pub fn checked(self, config: &Config) -> Result<Self, String> {
        if let Self::Bind(action, _, chord) = &self {
            ensure_bindable(*action, *chord)?;
        }
        if let Self::HideTitle(word) = &self
            && config.private_titles.len() >= MAX_PRIVATE_TITLES
            && !config.lists_title(word)
        {
            return Err(format!(
                "Pith can keep {MAX_PRIVATE_TITLES} window words out. Remove one first."
            ));
        }
        let mut next = config.clone();
        self.apply(&mut next);
        self.verified(next)?;
        Ok(self)
    }

    fn verified(&self, next: Config) -> Result<Config, String> {
        let next = next.valid()?;
        match self {
            Self::ModelPath(Some(_)) => next.ensure_model_file(),
            _ => Ok(next),
        }
    }

    pub fn persist(&self, path: &Path, apps: &'static AppCatalog) -> Result<(), String> {
        exclusive(|| self.persist_held(path, apps))
    }

    fn persist_held(&self, path: &Path, apps: &'static AppCatalog) -> Result<(), String> {
        let source = read(path)?.unwrap_or_default();
        let recovered = Config::recover_unchecked(&source, apps);
        if let Some(reason) = &recovered.unreadable {
            return Err(format!(
                "{CONFIG_FILE} could not be read ({reason}), so nothing was saved"
            ));
        }
        if recovered.locked() {
            return Err(format!(
                "a privacy list in {CONFIG_FILE} could not be read, so nothing was saved"
            ));
        }
        let before = recovered.config;
        let mut after = before.clone();
        self.apply(&mut after);
        self.verified(after.clone())?;
        let text = patch(&source, &before, &after)?;
        if text == source {
            return Ok(());
        }
        write_atomically_held(path, &text).map_err(|error| error.to_string())
    }
}

impl Config {
    pub fn auto_pause_on(&self) -> bool {
        self.auto_pause_after > 0
    }

    pub fn backend(&self, recommended: ModelPreset) -> Backend<'_> {
        match (&self.remote_url, &self.model_path) {
            (Some(url), _) => Backend::Remote {
                url,
                model: self.remote_model.as_deref(),
            },
            (None, Some(path)) => Backend::File(path),
            (None, None) => Backend::Preset(self.preset(recommended)),
        }
    }

    pub fn uses_preset(&self, recommended: ModelPreset, preset: ModelPreset) -> bool {
        self.backend(recommended) == Backend::Preset(preset)
    }

    pub fn same_backend(&self, other: &Self, recommended: ModelPreset) -> bool {
        self.backend(recommended) == other.backend(recommended)
            && (self.remote_url.is_some() || self.inference_runtime == other.inference_runtime)
            && self.models_dir == other.models_dir
            && self.threads == other.threads
            && self.context_tokens == other.context_tokens
            && self.idle_unload_secs == other.idle_unload_secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Chord;
    use crate::files::write_atomically;

    #[test]
    fn inference_runtime_round_trips_and_changes_the_local_backend() {
        let cpu = Config::from_toml("", &AppCatalog::EMPTY).unwrap();
        assert_eq!(cpu.inference_runtime, InferenceRuntime::Cpu);
        let mut gpu = cpu.clone();
        Setting::InferenceRuntime(InferenceRuntime::Gpu).apply(&mut gpu);
        assert!(!cpu.same_backend(&gpu, ModelPreset::Standard));
        let saved = Config::from_toml(&gpu.to_toml(), &AppCatalog::EMPTY).unwrap();
        assert_eq!(saved.inference_runtime, InferenceRuntime::Gpu);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pith-core-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn levels_and_lengths_are_distinct_and_recognised_after_a_toml_round_trip() {
        for level in Suggestions::ALL {
            let mut config = Config::default();
            level.apply(&mut config);
            let reloaded = Config::from_toml(&config.to_toml(), &AppCatalog::EMPTY).unwrap();
            assert_eq!(Suggestions::of(&reloaded), Some(level), "{level:?}");
        }
        assert_eq!(
            Suggestions::of(&Config::default()),
            Some(Suggestions::Normal)
        );
        let words = Length::ALL.map(Length::words);
        assert!(words[0] < words[1] && words[1] < words[2]);
        assert_eq!(Length::of(&Config::default()), Some(Length::Normal));
        for length in Length::ALL {
            let mut config = Config::default();
            length.apply(&mut config);
            let reloaded = Config::from_toml(&config.to_toml(), &AppCatalog::EMPTY).unwrap();
            assert_eq!(Length::of(&reloaded), Some(length), "{length:?}");
            assert_eq!(Suggestions::of(&reloaded), Some(Suggestions::Normal));
        }
        let custom = Config {
            max_words: 9,
            ..Config::default()
        };
        assert_eq!(Length::of(&custom), None);
    }

    #[test]
    fn a_preset_is_in_use_only_when_it_is_the_preset_backend() {
        let recommended = ModelPreset::Standard;
        let default = Config::default();
        assert!(default.uses_preset(recommended, ModelPreset::Standard));
        assert!(!default.uses_preset(recommended, ModelPreset::Large));
        let mut chosen = Config::default();
        Setting::Model(ModelPreset::Granite4).apply(&mut chosen);
        for preset in ModelPreset::ALL {
            assert_eq!(
                chosen.uses_preset(recommended, preset),
                preset == ModelPreset::Granite4,
                "{preset:?}"
            );
        }
        let remote = Config {
            remote_url: Some("https://example.com/v1".into()),
            model: Some(ModelPreset::Granite4),
            ..Config::default()
        };
        let own_file = Config {
            model_path: Some(PathBuf::from("own.gguf")),
            ..Config::default()
        };
        for external in [remote, own_file] {
            for preset in ModelPreset::ALL {
                assert!(!external.uses_preset(recommended, preset), "{preset:?}");
            }
        }
    }

    #[test]
    fn the_models_folder_and_the_own_file_are_saved_and_cleared_without_touching_other_lines() {
        let dir = scratch("folders");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let file = dir.join("own.gguf");
        std::fs::write(&file, "x").unwrap();
        std::fs::write(
            &path,
            "# mine
max_words = 9
",
        )
        .unwrap();
        let folder = PathBuf::from("D:/Pith models");
        let steps = [
            (Setting::ModelsDir(Some(folder.clone())), "models_dir"),
            (Setting::ModelPath(Some(file.clone())), "model_path"),
        ];
        for (setting, key) in &steps {
            setting.persist(&path, &AppCatalog::EMPTY).unwrap();
            assert!(stored(&path).contains(key), "{}", stored(&path));
        }
        let loaded = Config::from_toml(&stored(&path), &AppCatalog::EMPTY).unwrap();
        assert_eq!(loaded.models_dir, Some(folder));
        assert_eq!(loaded.model_path, Some(file));
        let before = stored(&path);
        Setting::ModelsDir(loaded.models_dir.clone())
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        assert_eq!(stored(&path), before);
        for (setting, key) in [
            (Setting::ModelPath(None), "model_path"),
            (Setting::ModelsDir(None), "models_dir"),
        ] {
            setting.persist(&path, &AppCatalog::EMPTY).unwrap();
            assert!(!stored(&path).contains(key), "{}", stored(&path));
        }
        assert!(stored(&path).starts_with(
            "# mine
max_words = 9"
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_models_folder_makes_the_worker_resolve_the_model_again() {
        let recommended = ModelPreset::Standard;
        let moved = Config {
            models_dir: Some(PathBuf::from("elsewhere")),
            ..Config::default()
        };
        assert!(!Config::default().same_backend(&moved, recommended));
        assert!(moved.same_backend(&moved.clone(), recommended));
    }

    #[test]
    fn choosing_a_model_is_saved_by_id_and_other_lines_stay() {
        let dir = scratch("choose");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "# mine
max_words = 9
model = \"large\"
",
        )
        .unwrap();
        Setting::Model(ModelPreset::Qwen35Large)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved,
            "# mine
max_words = 9
model = \"qwen3.5-2b\"
"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hand_tuned_values_match_no_level_and_other_fields_are_kept() {
        let mut config = Config {
            min_first_word_logprob: -1.23,
            max_words: 9,
            ..Config::default()
        };
        assert_eq!(Suggestions::of(&config), None);
        Suggestions::More.apply(&mut config);
        assert_eq!(config.max_words, 9);
        assert_eq!(Suggestions::of(&config), Some(Suggestions::More));
    }

    #[test]
    fn opacity_is_clamped_to_the_range_the_config_accepts() {
        for (asked, stored) in [(0, 10), (9, 10), (10, 10), (55, 55), (100, 100), (255, 100)] {
            let mut config = Config::default();
            Setting::GhostOpacity(asked).apply(&mut config);
            assert_eq!(config.ghost_opacity, stored, "{asked}");
            assert!(
                Config::from_toml(&config.to_toml(), &AppCatalog::EMPTY).is_ok(),
                "{asked}"
            );
        }
    }

    #[test]
    fn blocking_normalises_names_and_never_duplicates() {
        let mut config = Config {
            apps: &crate::apps::TESTED,
            ..Config::default()
        };
        assert!(config.block_app(r"C:\Apps\Slack.EXE"));
        assert_eq!(config.blocked_apps, ["Slack"]);
        for again in ["slack", "Slack.exe", r"D:\x\SLACK.exe"] {
            assert!(!config.block_app(again), "{again}");
        }
        for always in [crate::apps::TERMINAL, "KeePass.exe", "Code"] {
            assert!(!config.block_app(always), "{always}");
        }
        for empty in ["", "  ", ".exe", r"C:\dir\"] {
            assert!(!config.block_app(empty), "{empty:?}");
        }
        assert_eq!(config.blocked_apps, ["Slack"]);
    }

    #[test]
    fn unblocking_removes_every_spelling_and_leaves_the_rest() {
        let mut config = Config {
            blocked_apps: vec![
                "Foo.Bar.exe".into(),
                "slack".into(),
                "SLACK.exe".into(),
                "zoom".into(),
            ],
            apps: &crate::apps::TESTED,
            ..Config::default()
        };
        assert!(config.unblock_app("Slack"));
        assert_eq!(config.blocked_apps, ["Foo.Bar.exe", "zoom"]);
        assert!(!config.unblock_app("slack"));
        assert!(config.unblock_app("foo.bar"));
        assert!(!config.unblock_app("Foo"));
        assert_eq!(config.blocked_apps, ["zoom"]);
        assert!(!config.unblock_app(crate::apps::TERMINAL));
        assert!(config.is_blocked(crate::apps::TERMINAL));
    }

    #[test]
    fn save_round_trips_creates_parents_and_leaves_no_temporary_file() {
        let dir = scratch("save");
        let path = dir.join("nested").join("config.toml");
        let config = Config {
            enabled: false,
            blocked_apps: vec!["Zoom".into(), "名前".into()],
            ..Config::default()
        };
        write_atomically(&path, &config.to_toml()).unwrap();
        write_atomically(&path, &config.to_toml()).unwrap();
        let loaded =
            Config::from_toml(&std::fs::read_to_string(&path).unwrap(), &AppCatalog::EMPTY)
                .unwrap();
        assert_eq!(loaded, config);
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["config.toml"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tab_choice_is_stored_by_name_and_leaves_the_other_keys_alone() {
        let dir = scratch("tab");
        let path = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            "max_words = 9 # short
",
        )
        .unwrap();
        for (span, name) in [(TabAccepts::All, "all"), (TabAccepts::Phrase, "phrase")] {
            Setting::TabAccepts(span)
                .persist(&path, &AppCatalog::EMPTY)
                .unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                text.contains(&format!("tab_accepts = \"{name}\"")),
                "{text}"
            );
            assert!(text.contains("max_words = 9 # short"), "{text}");
            let loaded = Config::from_toml(&text, &AppCatalog::EMPTY).unwrap();
            assert_eq!(loaded.tab_accepts, span);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persisting_never_overwrites_a_file_it_cannot_read() {
        let dir = scratch("persist-invalid");
        let path = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        for broken in ["this is = not toml [", "blocked_apps = 3"] {
            std::fs::write(&path, broken).unwrap();
            assert!(
                Setting::Enabled(false)
                    .persist(&path, &AppCatalog::EMPTY)
                    .is_err()
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        }
        for broken in ["max_words = 0", "accept_keys = [\"Hyper+Tab\"]"] {
            std::fs::write(&path, broken).unwrap();
            assert!(
                Setting::Enabled(false)
                    .persist(&path, &AppCatalog::EMPTY)
                    .is_ok()
            );
            let saved = std::fs::read_to_string(&path).unwrap();
            assert!(saved.contains(broken) && saved.contains("enabled = false"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_failure_keeps_the_previous_file() {
        let dir = scratch("blocked");
        std::fs::create_dir_all(dir.join("config.toml.tmp")).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "enabled = false").unwrap();
        assert!(write_atomically(&path, &Config::default().to_toml()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "enabled = false");
        let _ = std::fs::remove_dir_all(&dir);
    }

    const COMMENTED: &str = r#"# Pith settings, edited by hand
max_words = 9 # keep suggestions short

# apps where Pith stays quiet
blocked_apps = [
  "Zoom", # video calls
  'Teams',
]

[unknown_table]
note = "kept"
"#;

    fn stored(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn persisting_keeps_comments_layout_and_unknown_keys_and_rewrites_values_in_place() {
        let dir = scratch("comments");
        let path = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, COMMENTED).unwrap();
        Setting::Enabled(false)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::Suggestions(Suggestions::More)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::Block("Slack".into())
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::Unblock("zoom".into())
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        let text = stored(&path);
        for kept in [
            "# Pith settings, edited by hand",
            "max_words = 9 # keep suggestions short",
            "# apps where Pith stays quiet",
            "'Teams',",
            "[unknown_table]",
            r#"note = "kept""#,
        ] {
            assert!(
                text.contains(kept),
                "{kept}
{text}"
            );
        }
        assert!(!text.contains("Zoom"), "{text}");
        assert!(
            text.contains(
                "min_first_word_logprob = -1.5
"
            ),
            "{text}"
        );
        assert!(text.contains("# video calls"), "{text}");
        let config = Config::from_toml(&text, &AppCatalog::EMPTY).unwrap();
        assert_eq!(config.blocked_apps, ["Teams", "Slack"]);
        assert_eq!(config.max_words, 9);
        assert!(!config.enabled);
        assert_eq!(Suggestions::of(&config), Some(Suggestions::More));
        let path = dir.join("short.toml");
        std::fs::write(
            &path,
            "# mine
ghost_opacity = 50 # faint
max_words = 6 # short ones
",
        )
        .unwrap();
        Setting::Length(Length::Long)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::GhostOpacity(70)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        assert_eq!(
            stored(&path),
            "# mine
ghost_opacity = 70 # faint
max_words = 10 # short ones
max_tokens = 27
"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persisting_a_no_op_leaves_the_file_byte_identical_and_writes_only_changed_keys() {
        let dir = scratch("noop");
        let path = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, COMMENTED).unwrap();
        Setting::Block("teams.exe".into())
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::Unblock("nothing".into())
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        Setting::Enabled(true)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        assert_eq!(stored(&path), COMMENTED);
        let sparse = dir.join("sparse.toml");
        Setting::Enabled(false)
            .persist(&sparse, &AppCatalog::EMPTY)
            .unwrap();
        assert_eq!(stored(&sparse).trim(), "enabled = false");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persisting_keeps_the_key_names_as_the_user_wrote_them() {
        let dir = scratch("keys");
        let path = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        let source = "accept_keys = [\"ctrl + j\"] # mine\nforce_trigger_key = \"f9\"\n";
        std::fs::write(&path, source).unwrap();
        Setting::Enabled(false)
            .persist(&path, &AppCatalog::EMPTY)
            .unwrap();
        let text = stored(&path);
        assert!(text.contains(source), "{text}");
        let config = Config::from_toml(&text, &AppCatalog::EMPTY).unwrap();
        assert_eq!(config.accept_keys, [Chord::parse("Ctrl+J").unwrap()]);
        assert_eq!(config.force_trigger_key, Chord::parse("F9").unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
