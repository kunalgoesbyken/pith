use super::session::on_wayland;

const OS_RELEASE: &str = "/etc/os-release";
const KERNEL_RELEASE: &str = "/proc/sys/kernel/osrelease";
const NAME_KEY: &str = "PRETTY_NAME=";

fn distribution() -> Option<String> {
    std::fs::read_to_string(OS_RELEASE)
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix(NAME_KEY))
        .map(|name| name.trim_matches('"').to_string())
}

pub fn os_name() -> String {
    let kernel = std::fs::read_to_string(KERNEL_RELEASE).unwrap_or_default();
    let session = if on_wayland() {
        "Wayland session"
    } else {
        "X11 session"
    };
    format!(
        "{}, kernel {}, {session}",
        distribution().unwrap_or_else(|| "Linux".to_string()),
        kernel.trim()
    )
}
