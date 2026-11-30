use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::lines::Tidied;
use super::profile::Profile;
use crate::config::stored::{aside_path, remove_if_present, set_aside, write_private};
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

fn unseal(vault: &dyn Vault, bytes: &[u8]) -> Result<Profile, String> {
    let plain = vault.open(bytes)?;
    parse(std::str::from_utf8(&plain).map_err(|error| error.to_string())?)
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
        let profile = match std::fs::read(&path) {
            Ok(bytes) => unseal(vault.as_ref(), &bytes).or_else(|_| {
                set_aside(&path)?;
                Ok::<_, String>(Profile::default())
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Profile::default(),
            Err(error) => return Err(error.to_string()),
        };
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
        let sealed = self.vault.seal(render(&profile)?.as_bytes())?;
        write_private(&self.path, &sealed).map_err(|error| error.to_string())?;
        self.profile = profile;
        Ok(())
    }

    pub fn erase(&mut self) -> Result<(), String> {
        let kept = remove_if_present(&aside_path(&self.path));
        let erased = remove_if_present(&self.path).and(kept);
        self.profile = Profile::default();
        erased
    }
}
