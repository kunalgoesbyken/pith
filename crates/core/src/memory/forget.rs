use std::time::Duration;

use super::item::Item;
use crate::apps::AppCatalog;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forgetting {
    Text(Vec<String>),
    Window { app: String, title: String },
    Last(Duration),
}

impl Forgetting {
    pub(crate) fn text_keys(&self) -> Vec<String> {
        match self {
            Self::Text(texts) => texts.iter().map(|text| Item::key_of(text)).collect(),
            Self::Window { .. } | Self::Last(_) => Vec::new(),
        }
    }

    pub(crate) fn covers_place(&self, apps: &AppCatalog, app: &str, title: &str) -> bool {
        match self {
            Self::Window {
                app: wanted,
                title: wanted_title,
            } => apps.same_app(wanted, app) && wanted_title == title,
            Self::Text(_) | Self::Last(_) => false,
        }
    }

    pub(crate) fn covers_age(&self, age: Duration) -> bool {
        matches!(self, Self::Last(span) if age <= *span)
    }

    pub(crate) fn covers_item(&self, apps: &AppCatalog, item: &Item, now: u64) -> bool {
        self.covers_place(apps, &item.app, &item.title)
            || self.covers_age(Duration::from_secs(now.saturating_sub(item.at)))
            || self.text_keys().contains(&item.key())
    }
}
