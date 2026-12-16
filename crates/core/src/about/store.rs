use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lines::Tidied;
use super::profile::Profile;
use crate::config::stored::{erase_owned, open_sealed, save_sealed};
use crate::style::Vault;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default)]
    line: Vec<String>,
}

pub struct ProfileStore {
    path: PathBuf,
    vault: Box<dyn Vault>,
    profile: Profile,
}

fn parse(source: &str) -> Result<Profile, String> {
    let document: Document = toml_edit::de::from_str(source).map_err(|error| error.to_string())?;
    if document.version != VERSION {
        return Err(format!("unknown profile version {}", document.version));
    }
    Ok(Profile::new(Tidied::typed(&document.line.join("\n")).lines))
}

fn render(profile: &Profile) -> Result<String, String> {
    let document = Document {
        version: VERSION,
        line: profile.lines().to_vec(),
    };
    toml_edit::ser::to_string_pretty(&document).map_err(|error| error.to_string())
}

impl ProfileStore {
    pub fn open(path: PathBuf, vault: Box<dyn Vault>) -> Result<Self, String> {
        let profile = open_sealed(&path, vault.as_ref(), parse)?.unwrap_or_default();
        Ok(Self {
            path,
            vault,
            profile,
        })
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn save(&mut self, profile: Profile) -> Result<(), String> {
        if profile.is_empty() {
            return self.erase();
        }
        save_sealed(&self.path, self.vault.as_ref(), &render(&profile)?)?;
        self.profile = profile;
        Ok(())
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.profile = Profile::default();
        erased
    }
}
