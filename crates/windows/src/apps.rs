use pith_core::AppCatalog;

const TRIMS_PASTED_SPACE: &[&str] = &["teams"];
const TRIMS_PASTED_SPACE_TITLE: &str = "Microsoft Teams";
const CARET_AT_LINE_START: &[&str] = &["brave"];
const CHROMIUM_BROWSERS: &[&str] = &[
    "chrome", "msedge", "brave", "vivaldi", "opera", "arc", "chromium",
];

pub fn is_chromium_browser(app: &str) -> bool {
    CHROMIUM_BROWSERS
        .iter()
        .any(|known| APPS.same_app(app, known))
}

pub fn reports_caret_at_line_start(app: &str) -> bool {
    CARET_AT_LINE_START
        .iter()
        .any(|known| APPS.same_app(app, known))
}

pub fn trims_pasted_space(app: &str, title: &str) -> bool {
    TRIMS_PASTED_SPACE
        .iter()
        .any(|known| APPS.same_app(known, app))
        || title.contains(TRIMS_PASTED_SPACE_TITLE)
}

pub static APPS: AppCatalog = AppCatalog {
    secure: &[
        "1Password",
        "KeePass",
        "KeePassXC",
        "Bitwarden",
        "Dashlane",
        "LastPass",
        "LockApp",
        "LogonUI",
        "consent",
        "CredentialUIBroker",
    ],
    terminal: &[
        "WindowsTerminal",
        "cmd",
        "powershell",
        "pwsh",
        "conhost",
        "wt",
    ],
    editor: &[
        "Code",
        "Cursor",
        "devenv",
        "idea64",
        "pycharm64",
        "rider64",
        "zed",
    ],
    aliases: &[("ms-teams", "teams")],
    ids: None,
};
