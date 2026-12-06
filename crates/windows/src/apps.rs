use pith_core::AppCatalog;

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
