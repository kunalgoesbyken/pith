#[cfg(target_os = "linux")]
mod frame {
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    use pith_linux::sources;

    const POLL: Duration = Duration::from_millis(100);
    const LIMIT: Duration = Duration::from_secs(10);

    pub fn run() -> ExitCode {
        let frames = match sources() {
            Ok((_, Some(frames))) => frames,
            Ok(_) => {
                eprintln!("this session does not report window frames");
                return ExitCode::FAILURE;
            }
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let started = Instant::now();
        while started.elapsed() < LIMIT {
            if let Some(rect) = frames.focused() {
                println!("{},{},{},{}", rect.x, rect.y, rect.width, rect.height);
                return ExitCode::SUCCESS;
            }
            std::thread::sleep(POLL);
        }
        eprintln!("no focused window was reported");
        ExitCode::FAILURE
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    frame::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
