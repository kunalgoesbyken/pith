pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const _: () = assert!(
    !REPOSITORY.is_empty(),
    "set repository.workspace = true in crates/core/Cargo.toml"
);
pub const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");
const FORM: &str = "bug_report.yml";
const UNRESERVED: [char; 4] = ['-', '_', '.', '~'];
const VERSION_BYTES: usize = 40;
const OS_BYTES: usize = 30;
const BUILD_BYTES: usize = 100;
const APP_BYTES: usize = 150;
const HAPPENED_BYTES: usize = 900;

pub struct Report<'a> {
    pub os: &'a str,
    pub os_build: &'a str,
    pub app: &'a str,
    pub reason: &'a str,
}

fn escaped(text: &str, budget: usize) -> String {
    let mut out = String::new();
    for character in text.chars() {
        let mut bytes = [0; 4];
        let piece: String = if character.is_ascii_alphanumeric() || UNRESERVED.contains(&character)
        {
            character.to_string()
        } else {
            character
                .encode_utf8(&mut bytes)
                .bytes()
                .map(|byte| format!("%{byte:02X}"))
                .collect()
        };
        if out.len() + piece.len() > budget {
            break;
        }
        out.push_str(&piece);
    }
    out
}

impl Report<'_> {
    pub fn url(&self) -> String {
        let happened = format!(
            "Pith showed no suggestion. What Pith knows: {}",
            self.reason
        );
        let fields = [
            ("version", env!("CARGO_PKG_VERSION"), VERSION_BYTES),
            ("os", self.os, OS_BYTES),
            ("os_build", self.os_build, BUILD_BYTES),
            ("app", self.app, APP_BYTES),
            ("happened", happened.as_str(), HAPPENED_BYTES),
        ];
        let mut url = format!("{ISSUES}/new?template={FORM}");
        for (key, value, budget) in fields {
            if !value.is_empty() {
                url.push_str(&format!("&{key}={}", escaped(value, budget)));
            }
        }
        url
    }
}
