use std::sync::Arc;

use pith_core::{
    Access, Config, Counts, ForegroundApp, MemoryKind, ModelPreset, Pause, Setting, Transfer,
};
use pith_windows::{
    AboutView, MeaningView, MemoryLine, MemoryView, Overview, Page, Rival, SettingsWindow,
    StatsView,
};

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_MOUSEWHEEL};

use crate::capture::{capture, park, pump, resize};

pub(crate) const FULL_PAGE: (i32, i32) = (880, 1000);
const SMALL_LAPTOP_CLIENT: (i32, i32) = (800, 392);
const PAGE_NAMES: [&str; 8] = [
    "home",
    "general",
    "shortcuts",
    "apps",
    "model",
    "about",
    "memory",
    "privacy",
];

fn memory_line(kind: MemoryKind, text: &str, (app, title): (&str, &str), when: &str) -> MemoryLine {
    MemoryLine {
        kind,
        text: text.to_string(),
        app: app.to_string(),
        title: title.to_string(),
        when: when.to_string(),
    }
}

fn sample_memory() -> MemoryView {
    let lines = vec![
        memory_line(
            MemoryKind::Wrote,
            "The offsite kickoff is on Thursday 14 March at 3 pm in Room B.",
            ("Outlook", "Re: Q3 offsite"),
            "12 minutes ago",
        ),
        memory_line(
            MemoryKind::Saw,
            "Harbor Catering can serve thirty people for a total of $4,200 including drinks.",
            ("Chrome", "Quote: catering"),
            "2 hours ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "I will send the revised budget to Priya on Friday.",
            ("Slack", "design-team"),
            "yesterday",
        ),
        memory_line(
            MemoryKind::Saw,
            "Flight LH 402 from Berlin to Lisbon departs Monday 3 June at 8:45 am.",
            ("Chrome", "Flights"),
            "3 days ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "Happy to join the call, anything after five in the evening works for me.",
            ("Outlook", "Re: Call"),
            "5 days ago",
        ),
        memory_line(
            MemoryKind::Wrote,
            "Quick update for the team, the hero visuals are approved.",
            ("Slack", "design-team"),
            "9 days ago",
        ),
        memory_line(
            MemoryKind::Saw,
            "Backend engineer interview is scheduled for Wednesday 6 March at 11 am.",
            ("Notion", "Hiring plan"),
            "12 days ago",
        ),
    ];
    MemoryView {
        lines: Arc::new(lines),
        meaning: MeaningView::Ready,
    }
}

pub(crate) fn sample_overview() -> Overview {
    Overview {
        memory: sample_memory(),
        style: Vec::new(),
        about: AboutView {
            lines: [
                "My name is Kunal Roy Choudhury",
                "I work at Harbor Studio as a product designer",
                "My manager is Priya Nair",
                "I live in Bengaluru",
                "Sign-off: Thanks, Kunal",
            ]
            .map(String::from)
            .to_vec(),
            noticed: vec!["Sign-off: Best, Kunal".to_string()],
        },
        people: Vec::new(),
        status: "Ready".into(),
        stats: StatsView {
            today: Counts {
                shown: 48,
                accepted: 17,
                accepted_words: 9,
                used: 26,
                words: 112,
                chars: 640,
            },
            total: Counts {
                shown: 12_480,
                accepted: 3_912,
                accepted_words: 2_207,
                used: 5_604,
                words: 41_530,
                chars: 236_400,
            },
            days: [0, 0, 40, 220, 310, 0, 90, 180, 260, 140, 75, 330, 205, 112],
        },
        pause: None,
        app: Some(ForegroundApp {
            name: "Slack".into(),
            access: Access::On,
            switch: Some(Setting::Block("Slack".into())),
            paused_until: None,
        }),
        start_with_windows: true,
    }
}

pub(crate) fn home(config: &Config, overview: &Overview, rival: Option<Rival>) -> SettingsWindow {
    let window = SettingsWindow::open(config, ModelPreset::Standard, overview).unwrap();
    window.set_rival(rival);
    window
}

const SCROLL_TO_END: i16 = i16::MIN;

fn scroll_to_end(window: &SettingsWindow) {
    let wheel = (SCROLL_TO_END as u16 as usize) << 16;
    unsafe {
        SendMessageW(
            window.hwnd(),
            WM_MOUSEWHEEL,
            Some(WPARAM(wheel)),
            Some(LPARAM(0)),
        );
    }
    pump();
}

fn page_shot(name: &str, window: &SettingsWindow, page: Page, (dpi, fallback): (u32, [u8; 3])) {
    window.show_page(page);
    park(window.hwnd(), dpi);
    resize(window.hwnd(), dpi, FULL_PAGE);
    capture(window.hwnd(), name, fallback);
    scroll_to_end(window);
    capture(window.hwnd(), &format!("{name}-end"), fallback);
}

pub(crate) fn pages(tag: &str, dpi: u32, fallback: [u8; 3]) {
    let config = Config {
        blocked_apps: vec!["Slack".into(), "Figma".into(), "Notion".into()],
        allowed_apps: vec!["Code".into()],
        ghost_opacity: 70,
        max_words: 10,
        long_memory: true,
        memory_meaning: true,
        ..Config::default()
    };
    let window = home(&config, &sample_overview(), None);
    for (page, label) in Page::ALL.into_iter().zip(PAGE_NAMES) {
        let name = format!("{label}-{tag}");
        page_shot(&name, &window, page, (dpi, fallback));
    }
}

pub(crate) fn fits_small_laptop(theme: &str, fallback: [u8; 3]) {
    let window = home(&Config::default(), &sample_overview(), None);
    window.show_page(Page::General);
    park(window.hwnd(), 144);
    resize(window.hwnd(), 144, SMALL_LAPTOP_CLIENT);
    capture(
        window.hwnd(),
        &format!("laptop-1366x768-150-{theme}"),
        fallback,
    );
}

pub(crate) fn variants(theme: &str, fallback: [u8; 3]) {
    let quiet = Overview {
        status: "Ready".into(),
        ..Overview::default()
    };
    let paused = Overview {
        pause: Some(Pause::Until("14:35".into())),
        status: "Paused until 14:35".into(),
        ..sample_overview()
    };
    let remote = Config {
        remote_url: Some("https://api.example.com/v1".into()),
        ..Config::default()
    };
    let cases = [
        (
            "home-new",
            Page::Home,
            Config::default(),
            quiet.clone(),
            None,
        ),
        (
            "about-new",
            Page::About,
            Config::default(),
            quiet.clone(),
            None,
        ),
        (
            "memory-new",
            Page::Memory,
            Config::default(),
            quiet.clone(),
            None,
        ),
        (
            "memory-downloading",
            Page::Memory,
            Config {
                long_memory: true,
                memory_meaning: true,
                memory_skip_apps: vec!["Banking".into()],
                ..Config::default()
            },
            Overview {
                memory: MemoryView {
                    meaning: MeaningView::Downloading(Transfer {
                        done: 12_000_000,
                        total: 31_000_000,
                        bytes_per_second: Some(900_000),
                    }),
                    ..sample_memory()
                },
                ..sample_overview()
            },
            None,
        ),
        ("home-paused", Page::Home, Config::default(), paused, None),
        (
            "home-rival",
            Page::Home,
            Config::default(),
            sample_overview(),
            Some(Rival::TextSuggestions),
        ),
        ("model-remote", Page::Model, remote, sample_overview(), None),
    ];
    for (name, page, config, overview, rival) in cases {
        let window = home(&config, &overview, rival);
        page_shot(&format!("{name}-{theme}-96"), &window, page, (96, fallback));
    }
}
