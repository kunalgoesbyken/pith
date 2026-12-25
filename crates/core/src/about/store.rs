use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lines::Tidied;
use super::profile::Profile;
use crate::files::{check_version, erase_owned, open_sealed, remove_asides, save_sealed};
use crate::vault::Vault;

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
    check_version(document.version, VERSION, "profile")?;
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
    pub const FILE: &str = "about.bin";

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
        let dropped = self
            .profile
            .lines()
            .iter()
            .any(|line| !profile.lines().contains(line));
        self.profile = profile;
        if dropped {
            remove_asides(&self.path, false);
        }
        Ok(())
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let erased = erase_owned(&self.path);
        self.profile = Profile::default();
        erased
    }
}
