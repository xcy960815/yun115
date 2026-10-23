use keyring::Entry;
use uuid::Uuid;

pub const KEYCHAIN_SERVICE: &str = "com.115free.desktop.next";
const AUTH_ACCOUNT: &str = "auth-session";
const SMOKE_ACCOUNT: &str = "m1-smoke";

#[derive(Debug, thiserror::Error)]
pub enum KeychainError {
    #[error("系统钥匙串操作失败")]
    Keyring(#[from] keyring::Error),
    #[error("钥匙串回读内容不一致")]
    Mismatch,
}

pub fn load_auth_session() -> Result<Option<String>, KeychainError> {
    let entry = Entry::new(KEYCHAIN_SERVICE, AUTH_ACCOUNT)?;
    match entry.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(KeychainError::Keyring(error)),
    }
}

pub fn save_auth_session(value: &str) -> Result<(), KeychainError> {
    let entry = Entry::new(KEYCHAIN_SERVICE, AUTH_ACCOUNT)?;
    entry.set_password(value)?;
    Ok(())
}

pub fn delete_auth_session() -> Result<(), KeychainError> {
    let entry = Entry::new(KEYCHAIN_SERVICE, AUTH_ACCOUNT)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(KeychainError::Keyring(error)),
    }
}

pub fn smoke_test() -> Result<(), KeychainError> {
    let entry = Entry::new(KEYCHAIN_SERVICE, SMOKE_ACCOUNT)?;
    let marker = Uuid::new_v4().to_string();

    entry.set_password(&marker)?;
    let read = entry.get_password();
    let delete = entry.delete_credential();

    if read? != marker {
        return Err(KeychainError::Mismatch);
    }
    delete?;
    Ok(())
}
