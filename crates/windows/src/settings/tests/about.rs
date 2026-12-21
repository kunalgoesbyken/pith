use super::*;

fn typed_text(window: &SettingsWindow, name: &str) -> String {
    ui::field::text(control(window, name))
}

#[test]
fn the_about_page_saves_typed_facts_and_reviews_pasted_memories_before_adding() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    take_events();
    typed_in(
        &window,
        "Your facts",
        "I live in Bengaluru\r\n\r\ni live in bengaluru\r\nMy manager is Priya",
    );
    typed_in(
        &window,
        "Pasted memories",
        "```\r\n[2025-03-01] - Lives in Mumbai\r\n- Likes tea\r\n```",
    );
    click(&window, "Review");
    assert_eq!(
        typed_text(&window, "Your facts"),
        "I live in Bengaluru\r\n\r\ni live in bengaluru\r\nMy manager is Priya"
    );
    assert_eq!(
        read(|model| model.review.clone().map(|review| review.lines)).flatten(),
        Some(vec!["Lives in Mumbai".to_string(), "Likes tea".to_string()])
    );
    assert_eq!(take_events(), []);
    click(&window, "Skip Likes tea");
    click(&window, "Add 1 line");
    assert_eq!(
        take_events(),
        [UiEvent::AddAbout(vec!["Lives in Mumbai".to_string()])]
    );
    assert_eq!(typed_text(&window, "Pasted memories"), "");
    click(&window, "Save");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout(
            "I live in Bengaluru\nMy manager is Priya".to_string()
        )]
    );
}

#[test]
fn a_refresh_does_not_overwrite_what_is_being_typed_but_new_saved_facts_replace_it() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    typed_in(&window, "Your facts", "half typed");
    let config = Config::default();
    let noticed = Overview {
        about: AboutView {
            lines: Vec::new(),
            noticed: vec!["Sign-off: Best, Kunal".to_string()],
        },
        ..Overview::default()
    };
    window.refresh(&config, &noticed);
    assert_eq!(typed_text(&window, "Your facts"), "half typed");
    click(&window, "Keep Best, Kunal");
    assert_eq!(
        take_events().last(),
        Some(&UiEvent::KeepNoticed("Sign-off: Best, Kunal".to_string()))
    );
    let saved = Overview {
        about: AboutView {
            lines: vec!["Sign-off: Best, Kunal".to_string()],
            noticed: Vec::new(),
        },
        ..Overview::default()
    };
    window.refresh(&config, &saved);
    assert_eq!(typed_text(&window, "Your facts"), "Sign-off: Best, Kunal");
}

#[test]
fn a_save_that_would_drop_a_line_is_refused_and_keeps_the_text_until_it_is_fixed() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    take_events();
    let long = "x".repeat(pith_core::MAX_LINE_CHARS + 1);
    let text = format!("short fact\r\n{long}");
    typed_in(&window, "Your facts", &text);
    click(&window, "Save");
    assert_eq!(take_events(), []);
    assert_eq!(typed_text(&window, "Your facts"), text);
    let note = read(|model| model.notice.clone()).flatten().unwrap();
    assert!(note.starts_with("Not saved."), "{note}");
    typed_in(&window, "Your facts", "short fact");
    click(&window, "Save");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout("short fact".to_string())]
    );
    assert_eq!(read(|model| model.notice.clone()).flatten(), None);
}

#[test]
fn forgetting_one_about_line_saves_the_rest_and_the_last_one_saves_nothing() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    about_lines(
        &window,
        &[
            "I live in Bengaluru",
            "Save & Forget",
            "My manager is Priya",
        ],
    );
    take_events();
    click(&window, "Forget Save & Forget");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout(
            "I live in Bengaluru\nMy manager is Priya".to_string()
        )]
    );
    assert_eq!(
        read(|model| model.overview.about.lines.clone()),
        Some(vec![
            "I live in Bengaluru".to_string(),
            "My manager is Priya".to_string()
        ])
    );
    click(&window, "Forget I live in Bengaluru");
    click(&window, "Forget My manager is Priya");
    assert_eq!(
        take_events(),
        [
            UiEvent::SaveAbout("My manager is Priya".to_string()),
            UiEvent::SaveAbout(String::new())
        ]
    );
}

#[test]
fn forgetting_a_line_keeps_facts_typed_but_not_saved_yet() {
    let _ui = ui::one_window_at_a_time();
    let window = open(&Config::default());
    window.show_page(Page::About);
    about_lines(&window, &["I live in Bengaluru", "My manager is Priya"]);
    take_events();
    typed_in(
        &window,
        "Your facts",
        "I live in Bengaluru\r\nMy manager is Priya\r\nI like tea",
    );
    click(&window, "Forget My manager is Priya");
    assert_eq!(
        take_events(),
        [UiEvent::SaveAbout("I live in Bengaluru".to_string())]
    );
    let shown = typed_text(&window, "Your facts");
    let lines: Vec<&str> = shown
        .split(['\r', '\n'])
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(lines, ["I live in Bengaluru", "I like tea"]);
    about_lines(&window, &["I live in Bengaluru"]);
    typed_in(&window, "Your facts", "I live in Bengaluru");
    click(&window, "Forget I live in Bengaluru");
    assert_eq!(typed_text(&window, "Your facts"), "");
}
