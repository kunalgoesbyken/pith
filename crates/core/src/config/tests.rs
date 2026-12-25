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
        ("context_chars = 20000", true),
        ("context_chars = 20001", false),
        ("context_chars = 100000", false),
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
        ("min_first_word_logprob = 0.5", false),
        ("min_word_end_logprob = 0.5", false),
        ("min_continue_logprob = 0.5", false),
        ("min_first_word_logprob = 0", true),
        ("min_word_end_logprob = 0", true),
        ("min_continue_logprob = 0", true),
        ("min_first_word_logprob = -1.5", true),
        ("min_word_end_logprob = -1.5", true),
        ("min_continue_logprob = -1.5", true),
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
    let error = Config::from_toml("accept_keys = [\"Hyper+Tab\"]", &AppCatalog::EMPTY).unwrap_err();
    assert!(error.contains("Hyper+Tab"), "{error}");
    assert!(error.contains("accept_keys"), "{error}");
    let error =
        Config::from_toml("force_trigger_key = \"Ctrl+\u{e9}\"", &AppCatalog::EMPTY).unwrap_err();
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
