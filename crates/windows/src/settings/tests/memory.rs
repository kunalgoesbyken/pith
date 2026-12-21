use super::*;

const KICKOFF: &str = "The offsite kickoff is on Thursday at three.";

const CATERING: &str = "The catering quote came to a fair price.";

#[test]
fn the_memory_page_lists_filters_and_forgets_items_and_apps() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![
                memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", "Re: Q3 offsite"),
                memory_line(MemoryKind::Saw, CATERING, "Chrome", "Quote"),
            ]),
            meaning: MeaningView::Failed("No internet.".into()),
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_meaning: true,
        memory_skip_apps: vec!["Banking".into()],
        memory_unused_apps: vec!["Chrome".into(), "Slack".into()],
        ..Config::default()
    };
    let window = SettingsWindow::open(&config, ModelPreset::Standard, &overview).unwrap();
    window.show_page(Page::Memory);
    take_events();
    click(&window, &format!("Delete {KICKOFF}"));
    click(&window, "Remember from Outlook");
    click(&window, "Remember from Banking");
    click(&window, "Use memory in Outlook");
    click(&window, "Use memory in Chrome");
    click(&window, "Use memory in Slack");
    click(&window, "Retry");
    click(&window, "Forget everything");
    assert_eq!(
        take_events(),
        [
            UiEvent::ForgetMemory(KICKOFF.to_string()),
            UiEvent::Apply(Setting::MemorySkip("Outlook".into())),
            UiEvent::Apply(Setting::MemoryUnskip("Banking".into())),
            UiEvent::Apply(Setting::MemoryUnuse("Outlook".into())),
            UiEvent::Apply(Setting::MemoryReuse("Chrome".into())),
            UiEvent::Apply(Setting::MemoryReuse("Slack".into())),
            UiEvent::RetryMeaning,
            UiEvent::ForgetAllMemory,
        ]
    );
    typed_in(&window, "Search memory", "CATERING quote");
    assert_eq!(
        read(|model| model.memory_query.clone()).as_deref(),
        Some("CATERING quote")
    );
    assert!(has_control(&format!("Delete {CATERING}")));
    assert!(!has_control(&format!("Delete {KICKOFF}")));
    typed_in(&window, "Search memory", "nothing like this");
    assert!(!has_control(&format!("Delete {CATERING}")));
    window.show_page(Page::General);
    window.show_page(Page::Memory);
    assert_eq!(
        read(|model| model.memory_query.clone()).as_deref(),
        Some("")
    );
    assert!(has_control(&format!("Delete {CATERING}")));
}

fn memory_item<'a>(layout: &'a layout::Layout, name: &str) -> Vec<&'a layout::Item> {
    layout
        .controls
        .iter()
        .map(|placed| &placed.item)
        .filter(|item| item.name == name)
        .collect()
}

#[test]
fn every_app_on_the_memory_page_has_both_switches_once_whichever_list_it_is_in() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![
                memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", ""),
                memory_line(MemoryKind::Saw, CATERING, "outlook", "Quote"),
            ]),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_skip_apps: vec!["outlook.exe".into(), "Banking".into()],
        memory_unused_apps: vec!["OUTLOOK".into(), "Slack".into()],
        ..Config::default()
    };
    let layout = built(Page::Memory, &config, &overview);
    for (app, remembered, used) in [
        ("Outlook", false, false),
        ("Banking", false, true),
        ("Slack", true, false),
    ] {
        for (name, on) in [
            (format!("Remember from {app}"), remembered),
            (format!("Use memory in {app}"), used),
        ] {
            let found = memory_item(&layout, &name);
            assert_eq!(found.len(), 1, "{name}");
            assert_eq!(found[0].checked, on, "{name}");
        }
    }
    let titles = list_rows(&layout)
        .iter()
        .filter(|row| {
            row.title
                .as_ref()
                .is_some_and(|(_, text)| text.ends_with("Outlook"))
        })
        .count();
    assert_eq!(titles, 2);
}

#[test]
fn the_export_button_is_off_with_nothing_saved_and_opens_the_picker_otherwise() {
    let _ui = ui::one_window_at_a_time();
    let config = Config::default();
    let empty = built(Page::Memory, &config, &Overview::default());
    let [button] = memory_item(&empty, "Export memory")[..] else {
        panic!("no export button");
    };
    assert!(!button.enabled);
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(vec![memory_line(MemoryKind::Wrote, KICKOFF, "Outlook", "")]),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let full = built(Page::Memory, &config, &overview);
    let [button] = memory_item(&full, "Export memory")[..] else {
        panic!("no export button");
    };
    assert!(button.enabled);
    assert_eq!(button.action, action::Action::ChooseMemoryExport);
    let captions = texts_of(Page::Memory, &full).captions;
    assert!(captions.iter().any(|line| line.contains("not encrypted")));
}

fn memory_page_of(
    lines: Vec<MemoryLine>,
    (skipped, unused): (&[&str], &[&str]),
) -> (layout::Layout, PageText) {
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(lines),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        memory_skip_apps: skipped.iter().map(|app| app.to_string()).collect(),
        memory_unused_apps: unused.iter().map(|app| app.to_string()).collect(),
        ..Config::default()
    };
    let layout = built(Page::Memory, &config, &overview);
    let text = texts_of(Page::Memory, &layout);
    (layout, text)
}

fn action_of(layout: &layout::Layout, name: &str) -> Option<action::Action> {
    memory_item(layout, name)
        .first()
        .map(|item| item.action.clone())
}

#[test]
fn the_memory_page_names_apps_plainly_and_still_sends_the_stem() {
    let _ui = ui::one_window_at_a_time();
    let (layout, text) = memory_page_of(
        vec![
            memory_line(MemoryKind::Wrote, KICKOFF, "ms-teams", "Chat | Priya"),
            memory_line(MemoryKind::Saw, CATERING, "zotero", ""),
        ],
        (&["outlook"], &["slack"]),
    );
    for (name, setting) in [
        (
            "Remember from Teams",
            Setting::MemorySkip("ms-teams".into()),
        ),
        ("Remember from Zotero", Setting::MemorySkip("zotero".into())),
        (
            "Remember from Outlook",
            Setting::MemoryUnskip("outlook".into()),
        ),
        (
            "Use memory in Teams",
            Setting::MemoryUnuse("ms-teams".into()),
        ),
        ("Use memory in Slack", Setting::MemoryReuse("slack".into())),
    ] {
        assert_eq!(
            action_of(&layout, name),
            Some(action::Action::Apply(setting)),
            "{name}"
        );
    }
    for raw in [
        "Remember from ms-teams",
        "Remember from zotero",
        "Use memory in ms-teams",
        "Use memory in slack",
    ] {
        assert_eq!(action_of(&layout, raw), None, "{raw}");
    }
    assert!(
        text.captions
            .iter()
            .any(|line| line == "Wrote in Teams: Chat | Priya, today")
    );
    assert!(
        text.captions
            .iter()
            .any(|line| line == "Seen in Zotero, today")
    );
}

#[test]
fn the_memory_search_finds_an_item_by_its_plain_name_or_its_stem() {
    let _ui = ui::one_window_at_a_time();
    let lines = vec![
        memory_line(MemoryKind::Wrote, KICKOFF, "ms-teams", "Chat"),
        memory_line(MemoryKind::Saw, CATERING, "explorer", "Downloads"),
    ];
    let overview = Overview {
        memory: MemoryView {
            lines: Arc::new(lines),
            meaning: MeaningView::Off,
        },
        ..Overview::default()
    };
    let config = Config {
        long_memory: true,
        ..Config::default()
    };
    for (query, name) in [
        ("teams", KICKOFF),
        ("Teams", KICKOFF),
        ("ms-teams", KICKOFF),
        ("MS-TEAMS", KICKOFF),
        ("teams chat", KICKOFF),
        ("file explorer", CATERING),
        ("explorer", CATERING),
    ] {
        let mut model = Model::new(
            (&config, ModelPreset::Standard),
            &overview,
            (Theme::detect(), ui::Scale(96)),
            layout::DEFAULT_CLIENT,
        );
        model.page = Page::Memory;
        model.memory_query = query.into();
        let found = layout::build(&model);
        assert!(
            action_of(&found, &format!("Delete {name}")).is_some(),
            "{query}"
        );
        let other = if name == KICKOFF { CATERING } else { KICKOFF };
        assert!(
            action_of(&found, &format!("Delete {other}")).is_none(),
            "{query}"
        );
    }
}
