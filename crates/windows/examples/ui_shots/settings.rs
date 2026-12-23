use pith_core::{
    Access, Config, Fix, ForegroundApp, ModelPreset, Pause, Remedy, Setting, Transfer, TrayCommand,
    WaitingItem, Why,
};
use pith_windows::{MeaningView, MemoryView, Overview, Page, Rival, SettingsWindow};

pub(crate) use crate::common::sample::{sample_memory, sample_overview};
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
    let quiet_in = |name: &str, access: Access, why: Why| Overview {
        app: Some(ForegroundApp {
            name: name.into(),
            access,
            switch: Some(Setting::Block(name.into())),
            paused_until: None,
        }),
        why: Some(why),
        ..sample_overview()
    };
    let password = Why {
        reason: "This is a password box. Pith never reads these.".into(),
        fix: None,
    };
    let turned_off = Why {
        reason: "You turned Pith off in Slack.".into(),
        fix: Some(Fix {
            label: "Turn on in Slack".into(),
            remedy: Remedy::Command(TrayCommand::ChangeApp),
        }),
    };
    let waiting_item = |(what, who, when): (&str, &str, &str), day| WaitingItem {
        key: format!("{what}{who}"),
        what: what.into(),
        who: who.into(),
        when: when.into(),
        day,
    };
    let waiting = Overview {
        waiting: vec![
            waiting_item(("I'll call the supplier tonight.", "Slack", "today"), 0),
            waiting_item(
                (
                    "I'll send the revised budget to Priya by Friday.",
                    "Slack",
                    "tomorrow",
                ),
                1,
            ),
        ],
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
            "home-why-password",
            Page::Home,
            Config::default(),
            quiet_in("Notepad", Access::On, password),
            None,
        ),
        (
            "home-why-off",
            Page::Home,
            Config::default(),
            quiet_in("Slack", Access::Off, turned_off),
            None,
        ),
        (
            "home-waiting",
            Page::Home,
            Config {
                waiting: true,
                long_memory: true,
                ..Config::default()
            },
            waiting,
            None,
        ),
        (
            "home-rival",
            Page::Home,
            Config::default(),
            sample_overview(),
            Some(Rival::TextSuggestions),
        ),
        ("model-remote", Page::Model, remote, sample_overview(), None),
        (
            "model-file",
            Page::Model,
            Config {
                model_path: Some("D:/models/Qwen3-1.7B-Q4_K_M.gguf".into()),
                ..Config::default()
            },
            sample_overview(),
            None,
        ),
    ];
    for (name, page, config, overview, rival) in cases {
        let window = home(&config, &overview, rival);
        page_shot(&format!("{name}-{theme}-96"), &window, page, (96, fallback));
    }
}
