use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;

use crate::domain::SubscriptionAccount;

const CREDENTIAL_TARGET_PREFIX: &str = "QuotaTray/account/";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("credential key is invalid")]
    InvalidKey,

    #[error("credential was not found")]
    NotFound,

    #[error("credential store failed: {0}")]
    Store(String),
}

pub trait CredentialStore {
    fn save_query_url(
        &self,
        credential_key: &str,
        query_url: &SecretString,
    ) -> Result<(), CredentialError>;
    fn load_query_url(&self, credential_key: &str) -> Result<SecretString, CredentialError>;
    fn delete(&self, credential_key: &str) -> Result<(), CredentialError>;
}

pub fn credential_key_for_account(account_id: uuid::Uuid) -> String {
    format!("{CREDENTIAL_TARGET_PREFIX}{account_id}")
}

pub fn remove_deleted_account_credentials(
    previous_accounts: &[SubscriptionAccount],
    current_accounts: &[SubscriptionAccount],
    credentials: &dyn CredentialStore,
) -> Result<(), CredentialError> {
    let current_keys = current_accounts
        .iter()
        .map(|account| account.credential_key.as_str())
        .collect::<HashSet<_>>();

    for account in previous_accounts {
        if !current_keys.contains(account.credential_key.as_str()) {
            credentials.delete(&account.credential_key)?;
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct MemoryCredentialStore {
    values: Arc<Mutex<HashMap<String, SecretString>>>,
}

impl MemoryCredentialStore {
    pub fn contains(&self, key: &str) -> bool {
        match self.values.lock() {
            Ok(values) => values.contains_key(key),
            Err(_) => false,
        }
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn save_query_url(
        &self,
        credential_key: &str,
        query_url: &SecretString,
    ) -> Result<(), CredentialError> {
        validate_key(credential_key)?;
        let mut values = self.values.lock().map_err(|_| {
            CredentialError::Store("memory credential store lock poisoned".to_string())
        })?;
        values.insert(
            credential_key.to_string(),
            SecretString::from(query_url.expose_secret().to_string()),
        );
        Ok(())
    }

    fn load_query_url(&self, credential_key: &str) -> Result<SecretString, CredentialError> {
        validate_key(credential_key)?;
        let values = self.values.lock().map_err(|_| {
            CredentialError::Store("memory credential store lock poisoned".to_string())
        })?;
        values
            .get(credential_key)
            .cloned()
            .ok_or(CredentialError::NotFound)
    }

    fn delete(&self, credential_key: &str) -> Result<(), CredentialError> {
        validate_key(credential_key)?;
        let mut values = self.values.lock().map_err(|_| {
            CredentialError::Store("memory credential store lock poisoned".to_string())
        })?;
        values.remove(credential_key);
        Ok(())
    }
}

#[cfg(windows)]
pub struct WindowsCredentialStore;

#[cfg(windows)]
impl WindowsCredentialStore {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl Default for WindowsCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl CredentialStore for WindowsCredentialStore {
    fn save_query_url(
        &self,
        credential_key: &str,
        query_url: &SecretString,
    ) -> Result<(), CredentialError> {
        windows_credential_store::save(credential_key, query_url)
    }

    fn load_query_url(&self, credential_key: &str) -> Result<SecretString, CredentialError> {
        windows_credential_store::load(credential_key)
    }

    fn delete(&self, credential_key: &str) -> Result<(), CredentialError> {
        windows_credential_store::delete(credential_key)
    }
}

fn validate_key(key: &str) -> Result<(), CredentialError> {
    if key.is_empty() || key.contains('\0') {
        Err(CredentialError::InvalidKey)
    } else {
        Ok(())
    }
}

#[cfg(windows)]
mod windows_credential_store {
    use std::ptr::null_mut;
    use std::slice;

    use secrecy::{ExposeSecret, SecretString};
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };
    use windows::core::{PCWSTR, PWSTR};

    use super::{CredentialError, validate_key};

    pub fn save(credential_key: &str, query_url: &SecretString) -> Result<(), CredentialError> {
        validate_key(credential_key)?;
        let mut target = wide_null(credential_key)?;
        let mut user_name = wide_null("QuotaTray")?;
        let mut secret = query_url.expose_secret().as_bytes().to_vec();

        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: u32::try_from(secret.len())
                .map_err(|_| CredentialError::Store("credential is too large".to_string()))?,
            CredentialBlob: secret.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user_name.as_mut_ptr()),
            ..Default::default()
        };

        let result = unsafe { CredWriteW(&credential, 0) };
        secret.fill(0);

        result.map_err(|error| CredentialError::Store(error.to_string()))
    }

    pub fn load(credential_key: &str) -> Result<SecretString, CredentialError> {
        validate_key(credential_key)?;
        let target = wide_null(credential_key)?;
        let mut credential_ptr = null_mut();

        unsafe {
            CredReadW(
                PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                None,
                &mut credential_ptr,
            )
        }
        .map_err(|error| {
            if is_not_found(&error) {
                CredentialError::NotFound
            } else {
                CredentialError::Store(error.to_string())
            }
        })?;

        let credential = unsafe { *credential_ptr };
        let blob_size = usize::try_from(credential.CredentialBlobSize)
            .map_err(|_| CredentialError::Store("credential size is invalid".to_string()))?;
        let secret = unsafe { slice::from_raw_parts(credential.CredentialBlob, blob_size) };
        let secret = secret.to_vec();
        unsafe { CredFree(credential_ptr.cast()) };

        let value = String::from_utf8(secret)
            .map_err(|_| CredentialError::Store("credential is not valid UTF-8".to_string()))?;

        Ok(SecretString::from(value))
    }

    pub fn delete(credential_key: &str) -> Result<(), CredentialError> {
        validate_key(credential_key)?;
        let target = wide_null(credential_key)?;

        match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) => {
                if is_not_found(&error) {
                    Ok(())
                } else {
                    Err(CredentialError::Store(error.to_string()))
                }
            }
        }
    }

    fn is_not_found(error: &windows::core::Error) -> bool {
        error.code() == ERROR_NOT_FOUND.to_hresult()
    }

    fn wide_null(value: &str) -> Result<Vec<u16>, CredentialError> {
        if value.contains('\0') {
            return Err(CredentialError::InvalidKey);
        }

        Ok(value.encode_utf16().chain([0]).collect())
    }
}

#[cfg(test)]
mod tests {
    use secrecy::{ExposeSecret, SecretString};
    use uuid::Uuid;

    use super::*;
    use crate::domain::ProviderKind;

    #[test]
    fn memory_store_round_trips_query_url() {
        let store = MemoryCredentialStore::default();
        let key = credential_key_for_account(Uuid::new_v4());
        let url = SecretString::from("https://example.test/path?token=secret");

        store.save_query_url(&key, &url).expect("save credential");
        let loaded = store.load_query_url(&key).expect("load credential");

        assert_eq!(loaded.expose_secret(), url.expose_secret());
    }

    #[test]
    fn deleting_account_removes_credential() {
        let store = MemoryCredentialStore::default();
        let removed = account("removed-key");
        let current = account("current-key");
        let secret = SecretString::from("https://example.test/path?token=secret");
        store
            .save_query_url(&removed.credential_key, &secret)
            .expect("save removed");
        store
            .save_query_url(&current.credential_key, &secret)
            .expect("save current");

        remove_deleted_account_credentials(&[removed], std::slice::from_ref(&current), &store)
            .expect("remove deleted credentials");

        assert!(!store.contains("removed-key"));
        assert!(store.contains(&current.credential_key));
    }

    #[test]
    fn invalid_key_is_rejected() {
        let store = MemoryCredentialStore::default();

        let result = store.save_query_url("", &SecretString::from("https://example.test"));

        assert!(matches!(result, Err(CredentialError::InvalidKey)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_store_reports_missing_credential() {
        let store = WindowsCredentialStore::new();
        let key = credential_key_for_account(Uuid::new_v4());

        let result = store.load_query_url(&key);

        assert!(matches!(result, Err(CredentialError::NotFound)));
    }

    #[cfg(windows)]
    #[test]
    fn windows_store_round_trips_query_url() {
        let store = WindowsCredentialStore::new();
        let key = credential_key_for_account(Uuid::new_v4());
        let url = SecretString::from("https://example.test/path?token=windows-test");

        let result = (|| {
            store.save_query_url(&key, &url)?;
            store.load_query_url(&key)
        })();
        store.delete(&key).expect("delete test credential");
        let loaded = result.expect("round trip Windows credential");

        assert_eq!(loaded.expose_secret(), url.expose_secret());
    }

    fn account(credential_key: &str) -> SubscriptionAccount {
        SubscriptionAccount {
            id: Uuid::new_v4(),
            name: "JMS".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: credential_key.to_string(),
            refresh_interval_minutes: None,
        }
    }
}
