use super::{AppCatalog, TESTED};

static CHROME_ID: AppCatalog = AppCatalog {
    aliases: &[("com.google.Chrome", "chrome")],
    ..AppCatalog::EMPTY
};

#[test]
fn well_known_apps_get_a_plain_name_in_any_spelling() {
    for (app, name) in [
        ("ms-teams", "Teams"),
        ("Teams", "Teams"),
        ("TEAMS.EXE", "Teams"),
        ("OUTLOOK", "Outlook"),
        ("olk", "Outlook"),
        ("WINWORD", "Word"),
        ("EXCEL", "Excel"),
        ("POWERPNT", "PowerPoint"),
        ("msedge", "Edge"),
        ("chrome", "Chrome"),
        ("CHROME", "Chrome"),
        ("firefox", "Firefox"),
        ("explorer", "File Explorer"),
        ("Notepad", "Notepad"),
        ("Discord", "Discord"),
        ("slack", "Slack"),
        ("devenv", "Visual Studio"),
        ("DEVENV.EXE", "Visual Studio"),
        ("pwsh", "PowerShell"),
        ("WindowsTerminal", "Windows Terminal"),
        ("idea64", "IntelliJ IDEA"),
        ("kgx", "GNOME Console"),
        ("iterm2", "iTerm2"),
        ("studio", "Android Studio"),
        ("zeditor", "Zed"),
        (
            "C:\\Program Files\\Microsoft Office\\root\\Office16\\WINWORD.EXE",
            "Word",
        ),
        ("/usr/bin/google-chrome", "Chrome"),
    ] {
        assert_eq!(TESTED.display_name(app), name, "{app}");
    }
}

#[test]
fn an_unknown_app_keeps_its_name_with_a_capital_first_letter() {
    for (app, name) in [
        ("zotero", "Zotero"),
        ("Zotero", "Zotero"),
        ("x.exe.exe", "X"),
        ("my-tool", "My-tool"),
        ("\u{e9}diteur", "\u{c9}diteur"),
        ("\u{540d}\u{524d}", "\u{540d}\u{524d}"),
        ("__proto__", "__proto__"),
        ("constructor", "Constructor"),
        ("toString", "ToString"),
    ] {
        assert_eq!(TESTED.display_name(app), name, "{app}");
    }
}

#[test]
fn an_empty_name_stays_empty() {
    for app in ["", "  ", ".exe", "dir\\", " .EXE "] {
        assert_eq!(TESTED.display_name(app), "", "{app:?}");
    }
}

#[test]
fn an_alias_is_resolved_before_the_name_is_looked_up() {
    assert_eq!(CHROME_ID.display_name("com.google.Chrome"), "Chrome");
    assert_eq!(
        TESTED.display_name("com.google.Chrome"),
        "Com.google.Chrome"
    );
}
