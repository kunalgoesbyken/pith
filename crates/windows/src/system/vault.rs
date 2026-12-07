use pith_core::{Vault, VaultError};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BUSY, ERROR_NO_SUCH_LOGON_SESSION, ERROR_NOT_ENOUGH_MEMORY,
    ERROR_OUTOFMEMORY, ERROR_SERVICE_NOT_ACTIVE, HLOCAL, LocalFree, WIN32_ERROR,
};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::Win32::System::Rpc::{
    RPC_S_CALL_FAILED, RPC_S_SERVER_TOO_BUSY, RPC_S_SERVER_UNAVAILABLE, RPC_STATUS,
};
use windows::core::PCWSTR;

const ENTROPY: &[u8] = b"pith-style-1";
const TRANSIENT: [WIN32_ERROR; 6] = [
    ERROR_ACCESS_DENIED,
    ERROR_NOT_ENOUGH_MEMORY,
    ERROR_OUTOFMEMORY,
    ERROR_BUSY,
    ERROR_SERVICE_NOT_ACTIVE,
    ERROR_NO_SUCH_LOGON_SESSION,
];
const TRANSIENT_RPC: [RPC_STATUS; 3] = [
    RPC_S_SERVER_UNAVAILABLE,
    RPC_S_SERVER_TOO_BUSY,
    RPC_S_CALL_FAILED,
];

fn is_transient(error: &windows::core::Error) -> bool {
    TRANSIENT
        .into_iter()
        .chain(TRANSIENT_RPC.map(|status| WIN32_ERROR(status.0 as u32)))
        .any(|code| error.code() == code.to_hresult())
}

pub struct DpapiVault;

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(output.pbData.cast()))) };
    bytes
}

impl Vault for DpapiVault {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, String> {
        let mut output = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &blob(plain),
                PCWSTR::null(),
                Some(&blob(ENTROPY)),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(|error| error.to_string())?;
        Ok(take(output))
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, VaultError> {
        let mut output = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &blob(sealed),
                None,
                Some(&blob(ENTROPY)),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(|error| {
            if is_transient(&error) {
                VaultError::Unavailable(error.to_string())
            } else {
                VaultError::Damaged(error.to_string())
            }
        })?;
        Ok(take(output))
    }
}
