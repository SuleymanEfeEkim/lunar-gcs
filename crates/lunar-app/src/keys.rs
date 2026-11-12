//! Management of MAVLink 2 signing keys: listing, generation, and deletion.
//!
//! Note: secrets are never displayed in UI strings, logs, or debug output. Only
//! the key name and its 4-byte hex fingerprint are surfaced.

use lunar_core::security::{KeyStore, SigningKey};
use serde::{Deserialize, Serialize};

/// Public summary of a signing key: name and fingerprint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyInfo {
    pub name: String,
    pub fingerprint: String,
}

/// Lists all signing keys available in the default key store.
pub fn list_signing_keys() -> Result<Vec<KeyInfo>, String> {
    let store = KeyStore::default_location();
    let names = store
        .list()
        .map_err(|e| format!("Anahtar klasörü okunamadı: {e}"))?;

    let mut keys = Vec::new();
    for name in names {
        if let Ok(k) = store.load(&name) {
            keys.push(KeyInfo {
                fingerprint: k.fingerprint(),
                name,
            });
        }
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

/// Creates a new signing key either randomly or derived from a passphrase.
pub fn create_signing_key(name: &str, passphrase: Option<&str>) -> Result<KeyInfo, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Anahtar adı boş olamaz".to_string());
    }

    let key = match passphrase.map(str::trim).filter(|p| !p.is_empty()) {
        Some(pass) => SigningKey::from_passphrase(pass)
            .map_err(|e| format!("Paroladan anahtar üretilemedi: {e}"))?,
        None => SigningKey::generate().map_err(|e| format!("Rastgele anahtar üretilemedi: {e}"))?,
    };

    let store = KeyStore::default_location();
    store
        .save(name, &key, false)
        .map_err(|e| format!("'{name}' anahtarı kaydedilemedi: {e}"))?;

    Ok(KeyInfo {
        name: name.to_string(),
        fingerprint: key.fingerprint(),
    })
}

/// Deletes an existing signing key by name.
pub fn delete_signing_key(name: &str) -> Result<(), String> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(format!("Geçersiz anahtar adı: '{name}'"));
    }

    let store = KeyStore::default_location();
    let path = store.dir().join(format!("{name}.key"));
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Anahtar dosyası silinemedi: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_and_delete_key_flow() {
        let test_name = format!("test_key_{}", std::process::id());
        // Clean up beforehand if exists
        let _ = delete_signing_key(&test_name);

        let created = create_signing_key(&test_name, Some("test_secret_passphrase"));
        assert!(created.is_ok(), "Key creation failed: {:?}", created.err());
        let info = created.unwrap();
        assert_eq!(info.name, test_name);
        assert_eq!(info.fingerprint.len(), 8);

        // Key should be in the list
        let list = list_signing_keys().unwrap();
        assert!(list.iter().any(|k| k.name == test_name));

        // Delete key
        let del = delete_signing_key(&test_name);
        assert!(del.is_ok());

        // Key should not be in the list
        let list_after = list_signing_keys().unwrap();
        assert!(!list_after.iter().any(|k| k.name == test_name));
    }
}
