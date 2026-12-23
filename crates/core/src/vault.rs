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
    fn encrypts(&self) -> bool {
        true
    }
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String>;
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, VaultError>;
}

pub struct PlainVault;

impl Vault for PlainVault {
    fn encrypts(&self) -> bool {
        false
    }

    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plain.to_vec())
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, VaultError> {
        Ok(sealed.to_vec())
    }
}
