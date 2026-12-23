use std::time::{Duration, Instant};

use pith_windows::{Inbound, UiEvent};

use crate::harness::clipboard::{clipboard_text, set_clipboard_text};
use crate::harness::rig::Rig;

const WAIT: Duration = Duration::from_secs(3);

pub(crate) fn fetch_report(rig: &Rig) -> String {
    set_clipboard_text("");
    rig.inbox.post(Inbound::Ui(UiEvent::CopyDiagnostics));
    let started = Instant::now();
    let mut copied = clipboard_text().filter(|text| text.starts_with("Pith "));
    while copied.is_none() && started.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(50));
        copied = clipboard_text().filter(|text| text.starts_with("Pith "));
    }
    copied.unwrap_or_default()
}

fn report_line(rig: &Rig, prefix: &str) -> String {
    let before = clipboard_text();
    let report = fetch_report(rig);
    if let Some(text) = before {
        set_clipboard_text(&text);
    }
    report
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn status_line(rig: &Rig) -> String {
    report_line(rig, "Status: ")
}

pub(crate) fn why_line(rig: &Rig) -> String {
    report_line(rig, "Why nothing shows: ")
}

pub(crate) fn copy_diagnostics(rig: &mut Rig) {
    let before = clipboard_text();
    let report = fetch_report(rig);
    let data_dir = rig.data_dir.display().to_string();
    rig.check(
        "copy diagnostics puts the version, system, model, settings and log section on the clipboard",
        report.starts_with(&format!("Pith {}", env!("CARGO_PKG_VERSION")))
            && ["System: Windows", "Model: ", "Settings:", "Last 50 log lines:"]
                .iter()
                .all(|part| report.contains(part)),
        report.lines().take(4).collect::<Vec<_>>().join(" | "),
    );
    rig.check(
        "the copied diagnostics hide the data folder and say no typed text is included",
        !report.contains(&data_dir) && report.contains("No text you typed is included."),
        report.lines().nth(6).unwrap_or_default().to_string(),
    );
    rig.check(
        "the copied diagnostics say why nothing shows, in plain words and without the model's error",
        report
            .lines()
            .any(|line| line.starts_with("Why nothing shows: ") && line.ends_with('.')),
        report.lines().nth(4).unwrap_or_default().to_string(),
    );
    if let Some(text) = before {
        set_clipboard_text(&text);
    }
}
