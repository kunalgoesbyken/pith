#[cfg(target_os = "linux")]
mod keys {
    use std::process::ExitCode;

    use pith_core::{Chord, Key, Registrar};
    use pith_linux::{capture, single_instance};
    use pith_shell::{Inbound, Inbox, Verdict};

    const READY_LINE: &str = "ready";
    const TAB_ID: i32 = 1;

    pub fn run() -> ExitCode {
        let verdict = match std::env::args().nth(1).as_deref() {
            Some("consume") => Verdict::Consume,
            Some("replay") => Verdict::Replay,
            _ => {
                eprintln!("needs consume or replay");
                return ExitCode::FAILURE;
            }
        };
        let (inbox, received) = Inbox::channel();
        let _instance = single_instance(inbox.clone());
        let capture = match capture(&inbox) {
            Ok(capture) => capture,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        if !capture.register(TAB_ID, &Chord::plain(Key::Tab)) {
            eprintln!("tab was not bound");
            return ExitCode::FAILURE;
        }
        eprintln!("{READY_LINE}");
        for message in received {
            match message {
                Inbound::Key(stroke) => {
                    println!("key {:?}", capture.resolve(stroke));
                    capture.release(verdict, stroke);
                    println!("released");
                }
                Inbound::Failed(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
                _ => {}
            }
        }
        ExitCode::SUCCESS
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    keys::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
