#[cfg(target_os = "linux")]
mod probe {
    use std::process::ExitCode;
    use std::sync::mpsc::channel;

    use pith_core::{Config, FieldSnapshot};
    use pith_linux::{
        APPS, Consent, Held, Inbox, Quit, Reader, Reading, Report, single_instance, sources,
    };

    const ALLOW_ACCESSIBILITY: &str = "--allow-accessibility";
    const BLOCK_APP: &str = "--block";
    const CLAIM: &str = "--claim";
    const NEARBY: &str = "--nearby";
    const READY_LINE: &str = "ready";

    struct Options {
        claim: bool,
        consent: Option<Consent>,
        config: Config,
    }

    fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut claim = false;
        let mut consent = None;
        let mut config = Config::with_apps(&APPS);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                ALLOW_ACCESSIBILITY => consent = Some(Consent::granted()),
                CLAIM => claim = true,
                NEARBY => config.nearby_context = true,
                BLOCK_APP => config.blocked_apps.push(
                    args.next()
                        .ok_or(format!("{BLOCK_APP} needs an app name"))?,
                ),
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(Options {
            claim,
            consent,
            config,
        })
    }

    fn describe(field: &FieldSnapshot) -> serde_json::Result<String> {
        let mut value = serde_json::to_value(field)?;
        value["nearby"] = serde_json::json!(field.nearby.fit(usize::MAX));
        serde_json::to_string(&value)
    }

    pub fn run() -> ExitCode {
        let options = match parse(std::env::args().skip(1)) {
            Ok(options) => options,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        };
        let (inbox, _received) = Inbox::channel();
        let _instance = options.claim.then(|| single_instance(inbox));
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
                Ok(Report::Reading(Reading::Field(field), _)) => match describe(&field) {
                    Ok(line) => println!("{line}"),
                    Err(error) => {
                        eprintln!("{error}");
                        return ExitCode::FAILURE;
                    }
                },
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
