use std::io::Write;
use std::path::Path;

use crate::common::{bgra_to_rgba, png};
use crate::sampler::{Frame, Report, Rule};

pub struct Row {
    pub pass: String,
    pub name: String,
    pub report: Report,
}

fn rule_name(rule: Option<Rule>) -> &'static str {
    match rule {
        Some(Rule::White) => "white window",
        Some(Rule::Jump) => "white jump",
        Some(Rule::Solid) => "solid colour",
        Some(Rule::Collapse) => "page colour gone",
        Some(Rule::Bare) => "ui gone, page colour only",
        None => "none",
    }
}

fn save(frame: &Frame, path: &Path) {
    let mut rgba = frame.pixels.clone();
    bgra_to_rgba(&mut rgba);
    let _ = std::fs::write(path, png(frame.size.0 as u32, frame.size.1 as u32, &rgba));
}

fn save_frames(row: &Row, directory: &str) {
    let stem = format!("{directory}/{}-{}", row.pass, row.name);
    if let Some((frame, earlier)) = &row.report.worst {
        save(frame, Path::new(&format!("{stem}-worst.png")));
        if let Some(earlier) = earlier {
            save(earlier, Path::new(&format!("{stem}-worst-before.png")));
        }
    }
    for (index, frame) in &row.report.flagged {
        save(frame, Path::new(&format!("{stem}-flash-{index}.png")));
    }
}

fn line(row: &Row) -> String {
    let report = &row.report;
    format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {:.1}% | {:.1}% ({}) | {} |",
        row.pass,
        row.name,
        report.captures,
        report.distinct,
        report.flashes,
        report.white_frames,
        report.bare_frames,
        report.native_frames,
        report.worst_white * 100.0,
        report.worst_score * 100.0,
        rule_name(report.worst_rule),
        report.worst_index,
    )
}

pub fn publish(rows: &[Row], directory: &str) -> usize {
    let mut table = String::from(
        "| pass | scenario | captures | distinct frames | flashes | frames over 30% white | frames with the UI gone | frames in the native button grey | worst white | worst score | worst frame |
|---|---|---|---|---|---|---|---|---|---|---|
",
    );
    for row in rows {
        save_frames(row, directory);
        table.push_str(&line(row));
        table.push('\n');
    }
    print!("{table}");
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY")
        && let Ok(mut summary) = std::fs::OpenOptions::new().append(true).open(path)
    {
        let _ = writeln!(summary, "## Flicker probe\n\n{table}");
    }
    rows.iter().map(|row| row.report.flashes).sum()
}
