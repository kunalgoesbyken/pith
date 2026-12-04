use std::io::Write;
use std::path::Path;

use crate::common::{bgra_to_rgba, png};
use crate::layout_check::sheet;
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
    if let Some(frame) = &row.report.unpresented_frame {
        save(frame, Path::new(&format!("{stem}-unpresented.png")));
    }
    if let Some((frame, earlier)) = &row.report.worst {
        save(frame, Path::new(&format!("{stem}-worst.png")));
        if let Some(earlier) = earlier {
            save(earlier, Path::new(&format!("{stem}-worst-before.png")));
        }
    }
    for segment in &row.report.segments {
        if let Some(((width, height), rgba)) = sheet(&segment.sheet) {
            let path = format!("{stem}-action-{}-sheet.png", segment.index);
            let _ = std::fs::write(path, png(width, height, &rgba));
        }
    }
    for (index, frame) in &row.report.flagged {
        save(frame, Path::new(&format!("{stem}-flash-{index}.png")));
    }
}

fn layout_cells(report: &Report) -> String {
    if !report.checked {
        return "- | - | - | -".to_string();
    }
    let total = |count: fn(&crate::layout_check::Segment) -> usize| {
        report.segments.iter().map(count).sum::<usize>()
    };
    format!(
        "{} | {} | {} | {}",
        total(|segment| segment.moved),
        total(|segment| segment.gone),
        total(|segment| segment.ghosts),
        total(|segment| segment.mixed),
    )
}

pub fn layout_faults(rows: &[Row]) -> usize {
    rows.iter()
        .flat_map(|row| &row.report.segments)
        .map(|segment| segment.faults())
        .sum()
}

fn say_segments(row: &Row) {
    for segment in &row.report.segments {
        println!(
            "LAYOUT {} {} action {} frames {} moved {} gone {} ghosts {} mixed {}",
            row.pass,
            row.name,
            segment.index,
            segment.frames,
            segment.moved,
            segment.gone,
            segment.ghosts,
            segment.mixed,
        );
        if let Some(detail) = &segment.detail {
            println!(
                "LAYOUT detail {} {} action {} {detail}",
                row.pass, row.name, segment.index
            );
        }
    }
}

fn line(row: &Row) -> String {
    let report = &row.report;
    format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {:.1}% | {:.1}% ({}) | {} | {} |",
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
        layout_cells(report),
    )
}

fn say_opening(row: &Row) {
    if let Some(after) = row.report.presented_after {
        println!(
            "OPEN {} {} visible-but-unpresented captures={} first-presented-after-ms={}",
            row.pass,
            row.name,
            row.report.unpresented,
            after.as_millis()
        );
    }
}

pub fn publish(rows: &[Row], directory: &str) -> usize {
    let mut table = String::from(
        "| pass | scenario | captures | distinct frames | flashes | frames over 30% white | frames with the UI gone | frames in the native button grey | worst white | worst score | worst frame | frames with moved rows | frames with a control gone | frames with a ghost button | frames with a mixed row state |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
",
    );
    for row in rows {
        save_frames(row, directory);
        say_opening(row);
        say_segments(row);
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
