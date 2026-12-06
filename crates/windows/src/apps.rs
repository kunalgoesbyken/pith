use pith_core::AppCatalog;

const TRIMS_PASTED_SPACE: &[&str] = &["teams"];
const TRIMS_PASTED_SPACE_TITLE: &str = "Microsoft Teams";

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
