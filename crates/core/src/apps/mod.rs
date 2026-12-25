mod names;
#[cfg(test)]
mod tests;

const PASTE_ONLY: &[&str] = &[
    "firefox",
    "firefox-bin",
    "firefox-esr",
    "firefox.real",
    "librewolf",
    "thunderbird",
    "thunderbird-bin",
    "tor-browser",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Secure,
    Terminal,
    Editor,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AppIds {
    pub prefix: &'static str,
    pub min_dots: usize,
}

impl AppIds {
    pub const MIN_DOTS: usize = 2;
}

#[derive(Debug, PartialEq, Eq)]
pub struct AppCatalog {
    pub secure: &'static [&'static str],
    pub terminal: &'static [&'static str],
    pub editor: &'static [&'static str],
    pub aliases: &'static [(&'static str, &'static str)],
    pub ids: Option<AppIds>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    On,
    OptedIn,
    OffByDefault,
    Off,
}

impl Access {
    pub fn is_blocked(self) -> bool {
        matches!(self, Self::OffByDefault | Self::Off)
    }
}

pub fn app_name(path_or_name: &str) -> &str {
    let leaf = path_or_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim();
    let mut stem = leaf;
    while stem.to_ascii_lowercase().ends_with(".exe") {
        stem = stem[..stem.len() - 4].trim_end();
    }
    stem
}

fn lowered(app: &str) -> impl Iterator<Item = char> + '_ {
    app.chars().flat_map(char::to_lowercase)
}

impl AppCatalog {
    pub const EMPTY: Self = Self {
        secure: &[],
        terminal: &[],
        editor: &[],
        aliases: &[],
        ids: None,
    };

    pub fn same_app(&self, a: &str, b: &str) -> bool {
        lowered(self.canonical(a)).eq(lowered(self.canonical(b)))
    }

    pub fn inserts_by_paste(&self, app: &str) -> bool {
        PASTE_ONLY.iter().any(|name| self.same_app(name, app))
    }

    pub fn id_of(&self, app: &str) -> String {
        lowered(self.canonical(app)).collect()
    }

    pub fn is_listed(&self, list: &[String], app: &str) -> bool {
        list.iter().any(|listed| self.same_app(listed, app))
    }

    pub fn distinct(&self, list: &[String]) -> Vec<String> {
        let mut kept: Vec<String> = Vec::with_capacity(list.len());
        for app in list {
            if !self.is_listed(&kept, app) {
                kept.push(app.clone());
            }
        }
        kept
    }

    pub(crate) fn add_listed(&self, list: &mut Vec<String>, app: &str) -> bool {
        let added = !self.is_listed(list, app) && !app_name(app).is_empty();
        if added {
            list.push(app_name(app).to_string());
        }
        added
    }

    pub(crate) fn remove_listed(&self, list: &mut Vec<String>, app: &str) -> bool {
        let before = list.len();
        list.retain(|listed| !self.same_app(listed, app));
        list.len() != before
    }

    pub fn display_name(&self, app: &str) -> String {
        names::plain(self.canonical(app))
    }

    fn canonical<'a>(&self, app: &'a str) -> &'a str {
        let name = app_name(app);
        self.alias_of(name).unwrap_or(name)
    }

    fn alias_of(&self, id: &str) -> Option<&'static str> {
        self.aliases
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(id))
            .map(|(_, alias)| *alias)
    }

    pub(crate) fn surface(&self, app: &str) -> Option<(Surface, &'static str)> {
        [
            (Surface::Secure, self.secure),
            (Surface::Terminal, self.terminal),
            (Surface::Editor, self.editor),
        ]
        .into_iter()
        .find_map(|(surface, names)| {
            names
                .iter()
                .find(|name| self.same_app(name, app))
                .map(|name| (surface, *name))
        })
    }

    pub(crate) fn editor(&self, app: &str) -> Option<&'static str> {
        self.surface(app)
            .and_then(|(surface, name)| (surface == Surface::Editor).then_some(name))
    }

    fn editors_among(&self, apps: &[String]) -> Vec<String> {
        let mut kept: Vec<String> = Vec::new();
        for name in apps.iter().filter_map(|app| self.editor(app)) {
            if !kept.iter().any(|known| known == name) {
                kept.push(name.to_string());
            }
        }
        kept
    }

    pub(crate) fn allowable_among(&self, apps: &[String]) -> Vec<String> {
        let mut kept = self.editors_among(apps);
        for app in apps.iter().filter(|app| self.is_unlisted_id(app)) {
            if !kept.iter().any(|known| self.same_app(known, app)) {
                kept.push(app.clone());
            }
        }
        kept
    }

    pub fn is_unlisted_id(&self, app: &str) -> bool {
        let Some(ids) = &self.ids else {
            return false;
        };
        let name = app_name(app);
        (name.starts_with(ids.prefix) || name.matches('.').count() >= ids.min_dots)
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            && self.alias_of(name).is_none()
    }
}

#[cfg(test)]
pub(crate) const TERMINAL: &str = "WindowsTerminal";

#[cfg(test)]
pub(crate) static TESTED: AppCatalog = AppCatalog {
    secure: &["1Password", "KeePass"],
    terminal: &[TERMINAL],
    editor: &["Code"],
    aliases: &[],
    ids: None,
};
