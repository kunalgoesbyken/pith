use std::path::PathBuf;

use super::memory::{Sample, StyleMemory};
use super::recipient::Recipient;
use crate::config::stored::{erase_owned, open_sealed, remove_asides, write_private};
use crate::{AppCatalog, Config};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultError {
    Damaged(String),
    Unavailable(String),
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Damaged(message) | Self::Unavailable(message)) = self;
        formatter.write_str(message)
    }
}

pub trait Vault: Send {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String>;
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, VaultError>;
}

pub struct PlainVault;

impl Vault for PlainVault {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, VaultError> {
        Ok(sealed.to_vec())
    }
}

pub struct StyleStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    apps: &'static AppCatalog,
    memory: StyleMemory,
}

impl StyleStore {
    pub fn open(
        path: PathBuf,
        vault: Box<dyn Vault>,
        apps: &'static AppCatalog,
    ) -> Result<Self, String> {
        let memory = open_sealed(&path, vault.as_ref(), |source| {
            StyleMemory::parse(source, apps)
        })?
        .unwrap_or_default();
        Ok(Self {
            path,
            vault,
            apps,
            memory,
        })
    }

    pub fn memory(&self) -> &StyleMemory {
        &self.memory
    }

    pub fn learn(&mut self, sample: Sample) -> Result<(), String> {
        let apps = self.apps;
        self.update(|memory| {
            memory.learn(sample, apps);
            true
        })
        .map(drop)
    }

    pub fn forget(&mut self, app: &str, text: &str) -> Result<(), String> {
        let apps = self.apps;
        self.forgetting(|memory| memory.forget(app, text, apps))
            .map(drop)
    }

    pub fn forget_person(&mut self, recipient: &Recipient) -> Result<(), String> {
        let apps = self.apps;
        self.forgetting(|memory| memory.forget_person(recipient, apps))
            .map(drop)
    }

    pub fn forget_blocked(&mut self, config: &Config) -> Result<bool, String> {
        self.forgetting(|memory| memory.forget_blocked(config))
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.memory.clear();
        erased
    }

    fn update(&mut self, change: impl FnOnce(&mut StyleMemory) -> bool) -> Result<bool, String> {
        let mut memory = self.memory.clone();
        if !change(&mut memory) {
            return Ok(false);
        }
        let sealed = self.vault.seal(memory.render()?.as_bytes())?;
        write_private(&self.path, &sealed).map_err(|error| error.to_string())?;
        self.memory = memory;
        Ok(true)
    }

    fn forgetting(
        &mut self,
        change: impl FnOnce(&mut StyleMemory) -> bool,
    ) -> Result<bool, String> {
        let changed = self.update(change)?;
        if changed {
            remove_asides(&self.path);
        }
        Ok(changed)
    }
}
