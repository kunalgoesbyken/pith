#[cfg(target_os = "linux")]
mod fakekey {
    use std::process::ExitCode;
    use std::time::Duration;

    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_registry::WlRegistry;
    use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
    use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

    const APPLICATION: &str = "pith-e2e";
    const REASON: &str = "press keys in a headless session";
    const DOWN: &str = "down:";
    const UP: &str = "up:";
    const GAP: Duration = Duration::from_millis(60);
    const SESSION: &str = "PITH_E2E_KDE";

    struct State;

    impl Dispatch<WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: <WlRegistry as wayland_client::Proxy>::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    delegate_noop!(State: OrgKdeKwinFakeInput);

    fn step(argument: &str) -> Option<(u32, u32)> {
        let (state, code) = match argument.strip_prefix(DOWN) {
            Some(code) => (1, code),
            None => (0, argument.strip_prefix(UP)?),
        };
        Some((code.parse().ok()?, state))
    }

    fn in_test_session() -> bool {
        std::env::var("CI").is_ok_and(|value| value == "true")
            && std::env::var(SESSION).is_ok_and(|value| value == "1")
    }

    pub fn run() -> ExitCode {
        if !in_test_session() {
            eprintln!("refusing to press keys outside the CI session kde.sh started");
            return ExitCode::FAILURE;
        }
        let steps: Option<Vec<(u32, u32)>> = std::env::args().skip(1).map(|a| step(&a)).collect();
        let Some(steps) = steps else {
            eprintln!("needs down:CODE or up:CODE with evdev codes");
            return ExitCode::FAILURE;
        };
        let connection = match Connection::connect_to_env() {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let (list, mut queue) = match registry_queue_init::<State>(&connection) {
            Ok(initial) => initial,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        let qh = queue.handle();
        let fake: OrgKdeKwinFakeInput = match list.bind(&qh, 1..=4, ()) {
            Ok(fake) => fake,
            Err(error) => {
                eprintln!("org_kde_kwin_fake_input: {error}");
                return ExitCode::FAILURE;
            }
        };
        fake.authenticate(APPLICATION.to_string(), REASON.to_string());
        let mut state = State;
        for (code, pressed) in steps {
            fake.keyboard_key(code, pressed);
            if queue.roundtrip(&mut state).is_err() {
                return ExitCode::FAILURE;
            }
            std::thread::sleep(GAP);
        }
        ExitCode::SUCCESS
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    fakekey::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
