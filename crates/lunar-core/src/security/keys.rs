//! MAVLink 2 signing keys: generation, passphrase derivation and on-disk storage.
//!
//! Keys never appear in logs (`Debug` is redacted). Files hold 64 hex characters.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("key name '{0}' is invalid (use letters, digits, '-' and '_')")]
    InvalidName(String),
    #[error("key file is not 64 hex characters")]
    InvalidFormat,
    #[error("an all-zero key is reserved for disabling signing")]
    ZeroKey,
    #[error("key '{0}' not found")]
    NotFound(String),
    #[error("key '{0}' already exists")]
    AlreadyExists(String),
    #[error("random number generator failed: {0}")]
    Random(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// 32-byte MAVLink 2 signing secret.
#[derive(Clone, PartialEq, Eq)]
pub struct SigningKey([u8; 32]);

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SigningKey(<redacted>, id {})", self.fingerprint())
    }
}

impl SigningKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Result<Self, KeyError> {
        if bytes == [0; 32] {
            return Err(KeyError::ZeroKey);
        }
        Ok(Self(bytes))
    }

    /// Fresh random key from the OS RNG.
    pub fn generate() -> Result<Self, KeyError> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| KeyError::Random(e.to_string()))?;
        Self::from_bytes(bytes)
    }

    /// SHA-256 of the passphrase — the same derivation Mission Planner and QGroundControl use,
    /// so a team can type one passphrase into any GCS.
    pub fn from_passphrase(passphrase: &str) -> Result<Self, KeyError> {
        let digest: [u8; 32] = Sha256::digest(passphrase.as_bytes()).into();
        Self::from_bytes(digest)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_hex(s: &str) -> Result<Self, KeyError> {
        let s = s.trim();
        if s.len() != 64 || !s.is_ascii() {
            return Err(KeyError::InvalidFormat);
        }
        let mut bytes = [0u8; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)
                .map_err(|_| KeyError::InvalidFormat)?;
        }
        Self::from_bytes(bytes)
    }

    /// Short public identifier (first 4 bytes of SHA-256 of the key) to tell keys apart
    /// on screen without revealing them.
    pub fn fingerprint(&self) -> String {
        let digest = Sha256::digest(self.0);
        digest[..4].iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Directory of named key files (`<dir>/<name>.key`).
#[derive(Debug, Clone)]
pub struct KeyStore {
    dir: PathBuf,
}

impl KeyStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `~/.lunaruav/keys` (or `./.lunaruav/keys` if no home directory is known).
    pub fn default_location() -> Self {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        Self::new(home.join(".lunaruav").join("keys"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, name: &str) -> Result<PathBuf, KeyError> {
        let valid = !name.is_empty()
            && name.len() <= 64
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return Err(KeyError::InvalidName(name.to_owned()));
        }
        Ok(self.dir.join(format!("{name}.key")))
    }

    pub fn save(&self, name: &str, key: &SigningKey, overwrite: bool) -> Result<PathBuf, KeyError> {
        let path = self.path(name)?;
        if path.exists() && !overwrite {
            return Err(KeyError::AlreadyExists(name.to_owned()));
        }
        fs::create_dir_all(&self.dir)?;
        fs::write(&path, format!("{}\n", key.to_hex()))?;
        restrict_permissions(&path)?;
        Ok(path)
    }

    pub fn load(&self, name: &str) -> Result<SigningKey, KeyError> {
        let path = self.path(name)?;
        let text = fs::read_to_string(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => KeyError::NotFound(name.to_owned()),
            _ => KeyError::Io(e),
        })?;
        SigningKey::from_hex(&text)
    }

    pub fn list(&self) -> Result<Vec<String>, KeyError> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "key").then(|| p.file_stem()?.to_str().map(str::to_owned))?
            })
            .collect();
        names.sort();
        Ok(names)
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> std::io::Result<()> {
    // Windows: the file lives in the user's profile, which is already private to the user.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passphrase_is_sha256() {
        // SHA-256("abc"), FIPS 180-2 test vector.
        let k = SigningKey::from_passphrase("abc").unwrap();
        assert_eq!(
            k.to_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hex_round_trip_and_validation() {
        let k = SigningKey::generate().unwrap();
        assert_eq!(SigningKey::from_hex(&k.to_hex()).unwrap(), k);
        assert!(SigningKey::from_hex("abcd").is_err());
        assert!(SigningKey::from_hex(&"zz".repeat(32)).is_err());
        assert!(matches!(
            SigningKey::from_hex(&"00".repeat(32)),
            Err(KeyError::ZeroKey)
        ));
    }

    #[test]
    fn debug_never_prints_the_secret() {
        let k = SigningKey::from_passphrase("abc").unwrap();
        let dbg = format!("{k:?}");
        assert!(!dbg.contains("ba7816bf"));
        assert!(dbg.contains("redacted"));
    }

    #[test]
    fn store_save_load_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = KeyStore::new(dir.path().join("keys"));
        assert!(store.list().unwrap().is_empty());
        let k = SigningKey::generate().unwrap();
        store.save("team-1", &k, false).unwrap();
        assert!(matches!(
            store.save("team-1", &k, false),
            Err(KeyError::AlreadyExists(_))
        ));
        assert_eq!(store.load("team-1").unwrap(), k);
        assert_eq!(store.list().unwrap(), vec!["team-1".to_owned()]);
        assert!(matches!(store.load("nope"), Err(KeyError::NotFound(_))));
        assert!(matches!(
            store.save("../evil", &k, false),
            Err(KeyError::InvalidName(_))
        ));
    }
}
