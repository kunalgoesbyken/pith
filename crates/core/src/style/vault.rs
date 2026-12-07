use std::path::PathBuf;

use super::memory::{Sample, StyleMemory};
use super::recipient::Recipient;
use crate::config::stored::{aside_path, remove_if_present, set_aside, write_private};
use crate::{AppCatalog, Config};

pub trait Vault: Send {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String>;
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String>;
}

pub struct PlainVault;

impl Vault for PlainVault {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
        Ok(sealed.to_vec())
    }
}

pub struct StyleStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    apps: &'static AppCatalog,
    memory: StyleMemory,
}

fn unseal(vault: &dyn Vault, bytes: &[u8], apps: &AppCatalog) -> Result<StyleMemory, String> {
    let plain = vault.open(bytes)?;
    let source = std::str::from_utf8(&plain).map_err(|error| error.to_string())?;
    StyleMemory::parse(source, apps)
}

impl StyleStore {
    pub fn open(
        path: PathBuf,
        vault: Box<dyn Vault>,
        apps: &'static AppCatalog,
    ) -> Result<Self, String> {
        let memory = match std::fs::read(&path) {
            Ok(bytes) => match unseal(vault.as_ref(), &bytes, apps) {
                Ok(memory) => memory,
                Err(_) => {
                    set_aside(&path)?;
                    StyleMemory::default()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => StyleMemory::default(),
            Err(error) => return Err(error.to_string()),
        };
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
        self.update(|memory| memory.forget(app, text, apps))
            .map(drop)
    }

    pub fn forget_person(&mut self, recipient: &Recipient) -> Result<(), String> {
        let apps = self.apps;
        self.update(|memory| memory.forget_person(recipient, apps))
            .map(drop)
    }

    pub fn forget_blocked(&mut self, config: &Config) -> Result<bool, String> {
        self.update(|memory| memory.forget_blocked(config))
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let kept = remove_if_present(&aside_path(&self.path));
        let erased = remove_if_present(&self.path).and(kept);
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
}
