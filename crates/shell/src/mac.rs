use pith_core::{AppCatalog, AppIds, Chord, Key};

use crate::keytable::Layout;

const TAB: u32 = 48;
const RIGHT: u32 = 124;
const ESCAPE: u32 = 53;
const SPACE: u32 = 49;
const SHIFT_FLAG: u32 = 0x0002_0000;
const CONTROL_FLAG: u32 = 0x0004_0000;
const OPTION_FLAG: u32 = 0x0008_0000;
const COMMAND_FLAG: u32 = 0x0010_0000;
const FUNCTION_KEYS: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
const CHARACTERS: [(char, u32); 36] = [
    ('a', 0),
    ('s', 1),
    ('d', 2),
    ('f', 3),
    ('h', 4),
    ('g', 5),
    ('z', 6),
    ('x', 7),
    ('c', 8),
    ('v', 9),
    ('b', 11),
    ('q', 12),
    ('w', 13),
    ('e', 14),
    ('r', 15),
    ('y', 16),
    ('t', 17),
    ('1', 18),
    ('2', 19),
    ('3', 20),
    ('4', 21),
    ('6', 22),
    ('5', 23),
    ('9', 25),
    ('7', 26),
    ('8', 28),
    ('0', 29),
    ('o', 31),
    ('u', 32),
    ('i', 34),
    ('p', 35),
    ('l', 37),
    ('j', 38),
    ('k', 40),
    ('n', 45),
    ('m', 46),
];

#[derive(Clone, Copy, Default)]
pub struct MacLayout;

impl Layout for MacLayout {
    fn keycode(&self, key: Key) -> Option<u32> {
        match key {
            Key::Tab => Some(TAB),
            Key::Right => Some(RIGHT),
            Key::Escape => Some(ESCAPE),
            Key::Space => Some(SPACE),
            Key::Char(c) => CHARACTERS
                .iter()
                .find(|(known, _)| *known == c.to_ascii_lowercase())
                .map(|(_, code)| *code),
            Key::Function(n) => FUNCTION_KEYS.get(usize::from(n).checked_sub(1)?).copied(),
        }
    }

    fn mask(&self, chord: &Chord) -> Option<u32> {
        Some(
            [
                (chord.shift, SHIFT_FLAG),
                (chord.ctrl, CONTROL_FLAG),
                (chord.alt, OPTION_FLAG),
                (chord.win, COMMAND_FLAG),
            ]
            .into_iter()
            .filter(|(held, _)| *held)
            .fold(0, |all, (_, flag)| all | flag),
        )
    }

    fn chord_bits(&self) -> u32 {
        SHIFT_FLAG | CONTROL_FLAG | OPTION_FLAG | COMMAND_FLAG
    }
}

const MIN_ID_DOTS: usize = 2;
const ID_PREFIX: &str = "com.";

pub static APPS: AppCatalog = AppCatalog {
    secure: &[
        "1password",
        "bitwarden",
        "keepassxc",
        "lastpass",
        "dashlane",
        "enpass",
        "keychain-access",
        "passwords",
        "security-agent",
        "login-window",
    ],
    terminal: &[
        "terminal",
        "iterm2",
        "alacritty",
        "kitty",
        "wezterm",
        "ghostty",
        "warp",
        "hyper",
        "tabby",
    ],
    editor: &[
        "code",
        "codium",
        "cursor",
        "windsurf",
        "zed",
        "idea",
        "pycharm",
        "webstorm",
        "clion",
        "goland",
        "rider",
        "rubymine",
        "phpstorm",
        "datagrip",
        "rustrover",
        "studio",
        "xcode",
    ],
    aliases: ALIASES,
    ids: Some(AppIds {
        prefix: ID_PREFIX,
        min_dots: MIN_ID_DOTS,
    }),
};

const ALIASES: &[(&str, &str)] = &[
    ("com.1password.1password", "1password"),
    ("com.agilebits.onepassword7", "1password"),
    ("com.agilebits.onepassword-osx", "1password"),
    ("com.bitwarden.desktop", "bitwarden"),
    ("org.keepassxc.keepassxc-ng", "keepassxc"),
    ("org.keepassxc.keepassxc", "keepassxc"),
    ("com.lastpass.lastpass", "lastpass"),
    ("com.dashlane.dashlanephonefinal", "dashlane"),
    ("in.sinew.enpass-desktop", "enpass"),
    ("com.apple.keychainaccess", "keychain-access"),
    ("com.apple.passwords", "passwords"),
    ("com.apple.securityagent", "security-agent"),
    ("com.apple.loginwindow", "login-window"),
    ("com.apple.terminal", "terminal"),
    ("com.googlecode.iterm2", "iterm2"),
    ("org.alacritty", "alacritty"),
    ("net.kovidgoyal.kitty", "kitty"),
    ("com.github.wez.wezterm", "wezterm"),
    ("com.mitchellh.ghostty", "ghostty"),
    ("dev.warp.warp-stable", "warp"),
    ("co.zeit.hyper", "hyper"),
    ("org.tabby", "tabby"),
    ("com.microsoft.vscode", "code"),
    ("com.microsoft.vscodeinsiders", "code"),
    ("com.vscodium", "codium"),
    ("com.todesktop.230313mzl4w4u92", "cursor"),
    ("com.exafunction.windsurf", "windsurf"),
    ("dev.zed.zed", "zed"),
    ("dev.zed.zed-preview", "zed"),
    ("com.jetbrains.intellij", "idea"),
    ("com.jetbrains.intellij.ce", "idea"),
    ("com.jetbrains.pycharm", "pycharm"),
    ("com.jetbrains.pycharm.ce", "pycharm"),
    ("com.jetbrains.webstorm", "webstorm"),
    ("com.jetbrains.clion", "clion"),
    ("com.jetbrains.goland", "goland"),
    ("com.jetbrains.rider", "rider"),
    ("com.jetbrains.rubymine", "rubymine"),
    ("com.jetbrains.phpstorm", "phpstorm"),
    ("com.jetbrains.datagrip", "datagrip"),
    ("com.jetbrains.rustrover", "rustrover"),
    ("com.google.android.studio", "studio"),
    ("com.apple.dt.xcode", "xcode"),
    ("com.google.chrome", "chrome"),
    ("com.google.chrome.canary", "chrome"),
    ("org.chromium.chromium", "chromium"),
    ("com.microsoft.edgemac", "msedge"),
    ("com.brave.browser", "brave"),
    ("com.operasoftware.opera", "opera"),
    ("org.mozilla.firefox", "firefox"),
    ("org.mozilla.thunderbird", "thunderbird"),
    ("com.microsoft.teams2", "teams"),
    ("com.microsoft.outlook", "outlook"),
    ("com.microsoft.word", "winword"),
    ("com.microsoft.excel", "excel"),
    ("com.microsoft.powerpoint", "powerpnt"),
    ("com.microsoft.onenote.mac", "onenote"),
    ("net.whatsapp.whatsapp", "whatsapp"),
    ("com.hnc.discord", "discord"),
    ("com.tinyspeck.slackmacgap", "slack"),
    ("ru.keepcoder.telegram", "telegram"),
    ("us.zoom.xos", "zoom"),
    ("notion.id", "notion"),
    ("md.obsidian", "obsidian"),
    ("com.apple.textedit", "TextEdit"),
    ("com.apple.notes", "Notes"),
    ("com.apple.mail", "Mail"),
    ("com.apple.ichat", "Messages"),
    ("com.apple.safari", "Safari"),
    ("com.apple.finder", "Finder"),
];

pub const PASTE_ONLY: &[&str] = &["firefox", "thunderbird"];

pub fn inserts_by_paste(app: &str) -> bool {
    PASTE_ONLY.iter().any(|name| APPS.same_app(name, app))
}
