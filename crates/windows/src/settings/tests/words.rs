use super::*;

#[test]
fn the_sidebar_wordmark_sits_beside_the_mark_and_above_the_pages() {
    let _ui = ui::one_window_at_a_time();
    let _window = open(&Config::default());
    let home = id_of("Home");
    let (mark, (name, text), sidebar, first) = read(|model| {
        let layout = &model.layout;
        let first = layout.control(home).map(|placed| placed.bounds.top);
        (layout.brand, layout.wordmark.clone(), layout.sidebar, first)
    })
    .unwrap();
    assert_eq!(text, "Pith");
    assert!(mark.right <= name.left && name.right <= sidebar.right);
    assert!(name.bottom <= first.unwrap());
    let centers = (mark.top + mark.bottom, name.top + name.bottom);
    assert!((centers.0 - centers.1).abs() <= 1, "{mark:?} {name:?}");
}

const MAX_CAPTION_CHARS: usize = 220;

const BANNED_WORDS: [&str; 6] = [
    "logprob",
    "token",
    "inference",
    "gguf",
    "threshold",
    "latency",
];

const SEPARATOR_DOT: char = '\u{b7}';

const LONG_STATUS: &str = "Error: the model could not be loaded because the file on this PC looks damaged, so Pith could not start suggesting text in any app";

fn sample_overview() -> Overview {
    Overview {
        status: "Ready".into(),
        auto_paused: vec!["Slack".into()],
        about: AboutView {
            lines: vec!["I live in Bengaluru".into()],
            noticed: vec!["Sign-off: Best, Kunal".into()],
        },
        style: vec![StyleLine {
            app: "Slack".into(),
            text: "Thanks for the update.".into(),
        }],
        ..Overview::default()
    }
}

fn configs() -> Vec<Config> {
    vec![
        Config::default(),
        Config {
            blocked_apps: vec!["Slack".into()],
            allowed_apps: vec!["Code".into()],
            ..Config::default()
        },
        Config {
            remote_url: Some("https://api.example.com/v1".into()),
            ..Config::default()
        },
    ]
}

fn every_page_text() -> Vec<PageText> {
    let _ui = ui::one_window_at_a_time();
    let overviews = [sample_overview(), Overview::default()];
    let mut found = Vec::new();
    for config in configs() {
        for overview in &overviews {
            for page in Page::ALL {
                let layout = built(page, &config, overview);
                found.push(texts_of(page, &layout));
            }
        }
    }
    found
}

#[test]
fn the_words_on_every_page_are_plain_and_never_joined_by_a_dot() {
    for text in every_page_text() {
        for line in &text.all {
            assert!(!line.contains(SEPARATOR_DOT), "{:?}: {line}", text.page);
            let lower = line.to_lowercase();
            for word in BANNED_WORDS {
                assert!(!lower.contains(word), "{:?}: {line}", text.page);
            }
        }
    }
}

#[test]
fn a_caption_is_short_enough_to_read_in_a_glance() {
    for text in every_page_text() {
        for caption in &text.captions {
            let length = caption.chars().count();
            assert!(
                length <= MAX_CAPTION_CHARS,
                "{:?}: {length} characters: {caption}",
                text.page
            );
        }
    }
}

#[test]
fn a_heading_never_repeats_the_page_title() {
    for text in every_page_text() {
        let title = text.page.label();
        for heading in &text.headings {
            assert_ne!(heading, title, "{:?}", text.page);
            assert!(
                !title.starts_with(heading.as_str()),
                "{:?}: {heading}",
                text.page
            );
        }
    }
}

#[test]
fn the_ghost_opacity_reads_as_a_percent() {
    let _ui = ui::one_window_at_a_time();
    let layout = built(Page::General, &Config::default(), &Overview::default());
    let values: Vec<String> = layout
        .blocks
        .iter()
        .filter_map(|block| match block {
            layout::Block::List(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| row.value.as_ref().map(|(_, text)| text.clone()))
        .collect();
    assert_eq!(values, [format!("{}%", Config::default().ghost_opacity)]);
}

#[test]
fn a_long_status_wraps_inside_the_home_banner_instead_of_being_cut() {
    let _ui = ui::one_window_at_a_time();
    let overview = Overview {
        status: LONG_STATUS.into(),
        ..Overview::default()
    };
    let layout = built(Page::Home, &Config::default(), &overview);
    let lead = layout.blocks.iter().find_map(|block| match block {
        layout::Block::Lead(bounds, _) => Some(*bounds),
        _ => None,
    });
    let bounds = lead.expect("the banner has a lead line");
    let one_line = ui::Scale(96).px(ui::Role::Body.line());
    assert!(ui::height(bounds) > one_line, "{bounds:?}");
}
