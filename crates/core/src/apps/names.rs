pub(super) const NAMES: &[(&str, &str)] = &[
    ("ms-teams", "Teams"),
    ("teams", "Teams"),
    ("outlook", "Outlook"),
    ("olk", "Outlook"),
    ("winword", "Word"),
    ("excel", "Excel"),
    ("powerpnt", "PowerPoint"),
    ("onenote", "OneNote"),
    ("msedge", "Edge"),
    ("chrome", "Chrome"),
    ("google-chrome", "Chrome"),
    ("google-chrome-stable", "Chrome"),
    ("chromium", "Chromium"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("opera", "Opera"),
    ("explorer", "File Explorer"),
    ("notepad", "Notepad"),
    ("notepad++", "Notepad++"),
    ("whatsapp", "WhatsApp"),
    ("whatsapp.root", "WhatsApp"),
    ("thunderbird", "Thunderbird"),
    ("discord", "Discord"),
    ("slack", "Slack"),
    ("telegram", "Telegram"),
    ("zoom", "Zoom"),
    ("notion", "Notion"),
    ("obsidian", "Obsidian"),
];

pub(super) fn plain(app: &str) -> String {
    if let Some((_, name)) = NAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(app))
    {
        return (*name).to_string();
    }
    let mut letters = app.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
