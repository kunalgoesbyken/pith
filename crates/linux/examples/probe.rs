#[cfg(target_os = "linux")]
mod probe {
    use std::process::ExitCode;
    use std::sync::mpsc::channel;

    use pith_core::{Config, FieldSnapshot, Placement, Rect};
    use pith_linux::{APPS, Consent, Reader, sources};
    use pith_shell::{Held, Quit, Reading, Report};

    const ALLOW_ACCESSIBILITY: &str = "--allow-accessibility";
    const BLOCK_APP: &str = "--block";
    const NEARBY: &str = "--nearby";
    const READY_LINE: &str = "ready";

    struct Options {
        consent: Option<Consent>,
        config: Config,
    }

    fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut consent = None;
        let mut config = Config::with_apps(&APPS);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                ALLOW_ACCESSIBILITY => consent = Some(Consent::granted()),
                NEARBY => config.nearby_context = true,
                BLOCK_APP => config.blocked_apps.push(
                    args.next()
                        .ok_or(format!("{BLOCK_APP} needs an app name"))?,
                ),
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(Options { consent, config })
    }

    fn rect(rect: Rect) -> serde_json::Value {
        serde_json::json!({
            "x": rect.x,
            "y": rect.y,
            "width": rect.width,
            "height": rect.height,
        })
    }

    fn placement(placement: Placement) -> serde_json::Value {
        match placement {
            Placement::Inline(at) => serde_json::json!({ "Inline": rect(at) }),
            Placement::Anchored(at) => serde_json::json!({ "Anchored": rect(at) }),
            Placement::BelowCaret(at) => serde_json::json!({ "BelowCaret": rect(at) }),
        }
    }

    fn describe(field: &FieldSnapshot, element: Option<Rect>) -> String {
        serde_json::json!({
            "field_id": field.field_id,
            "app": field.app,
            "before": field.before,
            "after": field.after.text(),
            "has_selection": field.has_selection,
            "is_password": field.is_password,
            "composing": field.composing,
            "private_window": field.private_window,
            "language": field.language,
            "placement": field.placement.map(placement),
            "field": element.map(rect),
            "nearby": field.nearby.fit(usize::MAX),
        })
        .to_string()
    }

    pub fn run() -> ExitCode {
        let options = match parse(std::env::args().skip(1)) {
            Ok(options) => options,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        };
        let (readings, received) = channel();
        let (desktop, frames) = match sources() {
            Ok(sources) => sources,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let reader = Reader::spawn(
            options.config,
            options.consent,
            desktop,
            frames,
            Held::default(),
            &Quit::default(),
            Box::new(move |report| {
                let _ = readings.send(report);
            }),
        );
        let _reader = match reader {
            Ok(reader) => reader,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        eprintln!("{READY_LINE}");
        for reading in received {
            match reading {
                Ok(Report::Inserted(_)) => {}
                Ok(Report::Reading(Reading::Field(field, element), _)) => {
                    println!("{}", describe(&field, element))
                }
                Ok(Report::Reading(Reading::Nothing, _)) => println!("null"),
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        ExitCode::SUCCESS
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    probe::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
