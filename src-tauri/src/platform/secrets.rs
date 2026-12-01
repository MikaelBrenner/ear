use keyring::Entry;

use super::SecretStore;
use crate::error::{EarError, EarResult};

const KEYRING_SERVICE: &str = "com.ear.app";

/// OS-backed credential vault: Windows Credential Manager or macOS Keychain.
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }

    #[cfg(test)]
    fn with_service(service: String) -> Self {
        Self { service }
    }

    fn entry(&self, key: &str) -> EarResult<Entry> {
        if key.trim().is_empty() {
            return Err(EarError::Secret("secret key must not be empty".to_string()));
        }
        Entry::new(&self.service, key).map_err(secret_error)
    }
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeyringSecretStore {
    fn set_secret(&self, key: &str, value: &str) -> EarResult<()> {
        self.entry(key)?.set_password(value).map_err(secret_error)
    }

    fn get_secret(&self, key: &str) -> EarResult<Option<String>> {
        match self.entry(key)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(secret_error(error)),
        }
    }

    fn delete_secret(&self, key: &str) -> EarResult<()> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(secret_error(error)),
        }
    }

    fn has_secret(&self, key: &str) -> EarResult<bool> {
        Ok(self.get_secret(key)?.is_some())
    }
}

fn secret_error(error: keyring::Error) -> EarError {
    EarError::Secret(error.to_string())
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Mutex};

    use super::*;

    #[derive(Default)]
    struct MockSecretStore {
        values: Mutex<HashMap<String, String>>,
    }

    impl SecretStore for MockSecretStore {
        fn set_secret(&self, key: &str, value: &str) -> EarResult<()> {
            self.values
                .lock()
                .expect("mock secrets")
                .insert(key.to_string(), value.to_string());
            Ok(())
        }

        fn get_secret(&self, key: &str) -> EarResult<Option<String>> {
            Ok(self.values.lock().expect("mock secrets").get(key).cloned())
        }

        fn delete_secret(&self, key: &str) -> EarResult<()> {
            self.values.lock().expect("mock secrets").remove(key);
            Ok(())
        }

        fn has_secret(&self, key: &str) -> EarResult<bool> {
            Ok(self.values.lock().expect("mock secrets").contains_key(key))
        }
    }

    #[test]
    fn secret_contract_supports_set_get_has_and_idempotent_delete() {
        let store = MockSecretStore::default();
        assert!(!store.has_secret("openai").expect("initial has"));
        assert_eq!(store.get_secret("openai").expect("initial get"), None);
        store
            .set_secret("openai", "disposable-test-value")
            .expect("set secret");
        assert!(store.has_secret("openai").expect("has after set"));
        assert_eq!(
            store
                .get_secret("openai")
                .expect("get after set")
                .as_deref(),
            Some("disposable-test-value")
        );
        store.delete_secret("openai").expect("delete secret");
        store
            .delete_secret("openai")
            .expect("delete missing secret");
        assert!(!store.has_secret("openai").expect("has after delete"));
    }

    /// Run explicitly on a desktop host; normal tests never touch the real vault.
    #[test]
    #[ignore = "requires an interactive OS credential vault"]
    fn real_keyring_round_trip_with_disposable_value() {
        let unique = uuid::Uuid::new_v4();
        let store = KeyringSecretStore::with_service(format!("com.ear.app.test.{unique}"));
        let key = format!("provider-{unique}");
        let value = format!("disposable-{unique}");

        store.set_secret(&key, &value).expect("real keyring set");
        let loaded = store.get_secret(&key).expect("real keyring get");
        let present = store.has_secret(&key).expect("real keyring has");
        store.delete_secret(&key).expect("real keyring delete");
        let missing = store.get_secret(&key).expect("real keyring missing");
        store
            .delete_secret(&key)
            .expect("real keyring repeated delete");

        assert_eq!(loaded.as_deref(), Some(value.as_str()));
        assert!(present);
        assert_eq!(missing, None);
    }
}
