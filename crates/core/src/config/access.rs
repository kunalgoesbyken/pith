use super::setting::Setting;
use super::{AppsMode, Config, MAX_PRIVATE_TITLES, MAX_TYPO_SKIP_WORDS, tidy_title};
use crate::apps::{Access, Surface, app_name};
use crate::recent::is_private_title;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppText {
    Normal,
    NotKept,
    Private,
}

impl AppText {
    pub const ALL: [Self; 3] = [Self::Normal, Self::NotKept, Self::Private];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::NotKept => "Not kept",
            Self::Private => "Private",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppChoice {
    pub setting: Setting,
    pub off_by_default: bool,
}

impl Config {
    pub fn access(&self, app: &str) -> Access {
        if app_name(app).is_empty() {
            return Access::Off;
        }
        let listed = |apps: &[String]| apps.iter().any(|listed| self.apps.same_app(listed, app));
        match self.apps.surface(app).map(|(surface, _)| surface) {
            Some(Surface::Secure | Surface::Terminal) => Access::Off,
            _ if listed(&self.blocked_apps) => Access::Off,
            Some(Surface::Editor) if listed(&self.allowed_apps) => Access::OptedIn,
            None if self.apps.is_unlisted_id(app) && listed(&self.allowed_apps) => Access::OptedIn,
            _ if self.apps_mode == AppsMode::Only && listed(&self.only_apps) => Access::On,
            _ if self.apps_mode == AppsMode::Only => Access::OffByDefault,
            Some(Surface::Editor) => Access::OffByDefault,
            None if self.apps.is_unlisted_id(app) => Access::OffByDefault,
            None => Access::On,
        }
    }

    pub fn is_blocked(&self, app: &str) -> bool {
        self.access(app).is_blocked()
    }

    pub fn app_choice(&self, app: &str) -> Option<AppChoice> {
        match self.access(app) {
            Access::On | Access::OptedIn => Some(AppChoice {
                setting: Setting::Block(app.to_string()),
                off_by_default: false,
            }),
            Access::OffByDefault => Some(AppChoice {
                setting: Setting::Allow(app.to_string()),
                off_by_default: true,
            }),
            Access::Off => None,
        }
    }

    pub fn switch_app(&self, app: &str) -> Option<Setting> {
        self.app_choice(app)
            .map(|choice| choice.setting)
            .or_else(|| {
                self.blocked_apps
                    .iter()
                    .any(|blocked| self.apps.same_app(blocked, app))
                    .then(|| Setting::Unblock(app.to_string()))
            })
    }

    pub fn skips_typo(&self, word: &str) -> bool {
        let word = word.to_lowercase();
        self.typo_skip_words
            .iter()
            .any(|skipped| skipped.to_lowercase() == word)
    }

    pub fn skip_typo(&mut self, word: &str) -> bool {
        let word = word.trim();
        if word.is_empty() || word.contains(char::is_whitespace) || self.skips_typo(word) {
            return false;
        }
        if self.typo_skip_words.len() == MAX_TYPO_SKIP_WORDS {
            self.typo_skip_words.remove(0);
        }
        self.typo_skip_words.push(word.to_string());
        true
    }

    pub fn unskip_typo(&mut self, word: &str) -> bool {
        let before = self.typo_skip_words.len();
        let word = word.to_lowercase();
        self.typo_skip_words
            .retain(|skipped| skipped.to_lowercase() != word);
        self.typo_skip_words.len() != before
    }

    pub fn remembers(&self, app: &str) -> bool {
        !self.apps.is_listed(&self.memory_skip_apps, app)
    }

    pub fn skip_memory(&mut self, app: &str) -> bool {
        self.apps.add_listed(&mut self.memory_skip_apps, app)
    }

    pub fn unskip_memory(&mut self, app: &str) -> bool {
        self.apps.remove_listed(&mut self.memory_skip_apps, app)
    }

    pub fn uses_memory_in(&self, app: &str) -> bool {
        !self.apps.is_listed(&self.memory_unused_apps, app)
    }

    pub fn unuse_memory(&mut self, app: &str) -> bool {
        self.apps.add_listed(&mut self.memory_unused_apps, app)
    }

    pub fn reuse_memory(&mut self, app: &str) -> bool {
        self.apps.remove_listed(&mut self.memory_unused_apps, app)
    }

    pub fn app_text(&self, app: &str) -> Option<AppText> {
        match (!self.remembers(app), !self.uses_memory_in(app)) {
            (false, false) => Some(AppText::Normal),
            (true, false) => Some(AppText::NotKept),
            (true, true) => Some(AppText::Private),
            (false, true) => None,
        }
    }

    pub fn set_app_text(&mut self, app: &str, level: AppText) -> bool {
        let before = (
            self.memory_skip_apps.clone(),
            self.memory_unused_apps.clone(),
        );
        match level {
            AppText::Normal => {
                self.unskip_memory(app);
                self.reuse_memory(app);
            }
            AppText::NotKept => {
                self.skip_memory(app);
                self.reuse_memory(app);
            }
            AppText::Private => {
                self.skip_memory(app);
                self.unuse_memory(app);
            }
        }
        before
            != (
                self.memory_skip_apps.clone(),
                self.memory_unused_apps.clone(),
            )
    }

    pub fn hides_title(&self, title: &str) -> bool {
        let lowered = title.to_lowercase();
        self.private_titles
            .iter()
            .any(|word| lowered.contains(&word.to_lowercase()))
    }

    pub fn is_private_window(&self, title: &str) -> bool {
        is_private_title(title) || self.hides_title(title)
    }

    pub fn lists_title(&self, word: &str) -> bool {
        let lowered = word.trim().to_lowercase();
        self.private_titles
            .iter()
            .any(|kept| kept.to_lowercase() == lowered)
    }

    pub fn hide_title(&mut self, word: &str) -> bool {
        let Some(word) = tidy_title(word) else {
            return false;
        };
        if self.lists_title(&word) || self.private_titles.len() >= MAX_PRIVATE_TITLES {
            return false;
        }
        self.private_titles.push(word);
        true
    }

    pub fn show_title(&mut self, word: &str) -> bool {
        let before = self.private_titles.len();
        let lowered = word.trim().to_lowercase();
        self.private_titles
            .retain(|kept| kept.to_lowercase() != lowered);
        self.private_titles.len() != before
    }

    pub fn block_app(&mut self, app: &str) -> bool {
        match self.access(app) {
            Access::On if self.apps_mode == AppsMode::Only => {
                self.apps.remove_listed(&mut self.only_apps, app)
            }
            Access::On => {
                self.blocked_apps.push(app_name(app).to_string());
                true
            }
            Access::OptedIn => self.disallow_app(app),
            Access::OffByDefault | Access::Off => false,
        }
    }

    pub fn unblock_app(&mut self, app: &str) -> bool {
        let before = self.blocked_apps.len();
        self.blocked_apps
            .retain(|blocked| !self.apps.same_app(blocked, app));
        self.blocked_apps.len() != before
    }

    pub fn allow_app(&mut self, app: &str) -> bool {
        if self.apps_mode == AppsMode::Only && self.access(app) == Access::OffByDefault {
            return self.apps.add_listed(&mut self.only_apps, app);
        }
        let Some(editor) = self
            .apps
            .editor(app)
            .filter(|_| self.access(app) == Access::OffByDefault)
        else {
            return false;
        };
        self.allowed_apps.push(editor.to_string());
        true
    }

    pub fn disallow_app(&mut self, app: &str) -> bool {
        let before = self.allowed_apps.len() + self.only_apps.len();
        self.allowed_apps
            .retain(|allowed| !self.apps.same_app(allowed, app));
        self.only_apps
            .retain(|listed| !self.apps.same_app(listed, app));
        self.allowed_apps.len() + self.only_apps.len() != before
    }
}
