use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};

use pith_core::{erase_owned, expire_copies, log};

pub struct StoreSlot<S> {
    store: Option<S>,
    file: Option<PathBuf>,
    name: &'static str,
}

impl<S> StoreSlot<S> {
    pub fn open(
        file: Option<PathBuf>,
        name: &'static str,
        open: impl FnOnce(&Path) -> Result<S, String>,
    ) -> Self {
        let store = file.as_deref().and_then(|path| {
            open(path)
                .inspect_err(|error| log(&format!("{name} not loaded: {error}")))
                .ok()
        });
        Self { store, file, name }
    }

    pub fn reopen(&mut self, open: impl FnOnce(&Path) -> Result<S, String>) -> bool {
        let (None, Some(path)) = (&self.store, &self.file) else {
            return false;
        };
        let Ok(store) = open(path) else {
            return false;
        };
        log(&format!("{} loaded after an earlier failure", self.name));
        self.store = Some(store);
        true
    }

    pub fn erase(
        &mut self,
        erase: impl FnOnce(&mut S) -> Result<(), String>,
    ) -> Result<(), String> {
        match (self.store.as_mut(), &self.file) {
            (Some(store), _) => erase(store),
            (None, Some(path)) => erase_owned(path),
            (None, None) => Ok(()),
        }
    }

    pub fn expire_copies(&self) {
        if let Some(path) = &self.file {
            expire_copies(path);
        }
    }
}

impl<S> Deref for StoreSlot<S> {
    type Target = Option<S>;

    fn deref(&self) -> &Option<S> {
        &self.store
    }
}

impl<S> DerefMut for StoreSlot<S> {
    fn deref_mut(&mut self) -> &mut Option<S> {
        &mut self.store
    }
}
