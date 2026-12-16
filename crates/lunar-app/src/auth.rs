//! User authentication, roles, permission table, and local file-backed user store.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::Argon2;
use argon2::password_hash::{
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng,
};
use serde::{Deserialize, Serialize};

/// User roles with hierarchical permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Admin,
    Moderator,
    Viewer,
}

impl Role {
    /// Returns the localized label for this role.
    pub fn label(self) -> &'static str {
        use lunar_core::lang::pick;
        match self {
            Self::Admin => pick("Yönetici", "Admin"),
            Self::Moderator => pick("Moderatör", "Moderator"),
            Self::Viewer => pick("Seyirci", "Viewer"),
        }
    }
}

/// Granular permissions checked before executing sensitive operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// see telemetry/map/messages, download logs
    ViewTelemetry,
    /// start the mission on the vehicle
    StartMission,
    /// pause (BRAKE), RTL, land
    SafetyCommand,
    /// arm/disarm, takeoff, mode change, goto
    FlightControl,
    /// upload/clear mission, fence, rally
    MissionEdit,
    /// param write, calibration, motor test, ESC, firmware, RC write, reboot
    VehicleConfig,
    /// connect/disconnect, signing keys, settings, users, plugins
    AppAdmin,
}

/// Checks whether a given role is allowed to perform an action requiring `perm`.
///
/// Admin: everything.
/// Moderator: ViewTelemetry, StartMission, SafetyCommand.
/// Viewer: ViewTelemetry only.
#[allow(clippy::match_like_matches_macro)]
pub fn allows(role: Role, perm: Permission) -> bool {
    match (role, perm) {
        (Role::Admin, _) => true,
        (
            Role::Moderator,
            Permission::ViewTelemetry | Permission::StartMission | Permission::SafetyCommand,
        ) => true,
        (Role::Viewer, Permission::ViewTelemetry) => true,
        _ => false,
    }
}

/// A user registered in the local user store.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub username: String,
    pub role: Role,
    pub password_hash: String,
    pub created_at: u64,
}

impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("username", &self.username)
            .field("role", &self.role)
            .field("password_hash", &"<redacted>")
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Authentication and user store errors with user-facing messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    InvalidCredentials,
    LockedOut,
    WeakPassword,
    InvalidUsername,
    UserExists,
    UnknownUser,
    LastAdmin,
    Io(String),
    Hash,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use lunar_core::lang::{is_english, pick};
        match self {
            Self::InvalidCredentials => f.write_str(pick(
                "Kullanıcı adı veya şifre hatalı",
                "Invalid username or password",
            )),
            Self::LockedOut => f.write_str(pick(
                "Çok fazla hatalı deneme, 60 sn bekleyin",
                "Too many failed attempts, wait 60 s",
            )),
            Self::WeakPassword => f.write_str(pick(
                "Şifre en az 8 karakter olmalı",
                "Password must be at least 8 characters",
            )),
            Self::InvalidUsername => f.write_str(pick(
                "Kullanıcı adı 3-32 karakter olmalı (harf, rakam, . _ -)",
                "Username must be 3-32 characters (letters, digits, . _ -)",
            )),
            Self::UserExists => f.write_str(pick(
                "Bu kullanıcı adı zaten var",
                "This username already exists",
            )),
            Self::UnknownUser => f.write_str(pick("Kullanıcı bulunamadı", "User not found")),
            Self::LastAdmin => f.write_str(pick(
                "Son yönetici silinemez veya rolü düşürülemez",
                "The last admin cannot be deleted or demoted",
            )),
            Self::Io(s) => {
                if is_english() {
                    write!(f, "Could not read/write user file: {s}")
                } else {
                    write!(f, "Kullanıcı dosyası okunamadı/yazılamadı: {s}")
                }
            }
            Self::Hash => f.write_str(pick("Şifre işlenemedi", "Could not process password")),
        }
    }
}

impl std::error::Error for AuthError {}

fn dummy_hash() -> &'static str {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DUMMY.get_or_init(|| {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(b"dummy_password_for_timing_protection", &salt)
            .map(|h| h.to_string())
            .unwrap_or_else(|_| {
                "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHQ$P/d67eYfB3gY8hP+kHq+hR4jN2/T5eW1v7K5e7a9x6Y".to_string()
            })
    })
}

fn validate_username(username: &str) -> Result<(), AuthError> {
    if username.len() < 3 || username.len() > 32 {
        return Err(AuthError::InvalidUsername);
    }
    if !username
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    {
        return Err(AuthError::InvalidUsername);
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    if password.chars().count() < 8 {
        return Err(AuthError::WeakPassword);
    }
    Ok(())
}

/// Local user store managing user records and brute-force lockout tracking.
pub struct UserStore {
    path: PathBuf,
    users: Vec<User>,
    failures: HashMap<String, (u32, Option<Instant>)>,
}

impl UserStore {
    /// Canonical default path to `~/.lunaruav/users.json`.
    pub fn default_path() -> PathBuf {
        let home = directories::BaseDirs::new()
            .map(|b| b.home_dir().to_path_buf())
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".lunaruav").join("users.json")
    }

    /// An empty store that will save to `path` (used when the file is unreadable).
    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            users: Vec::new(),
            failures: HashMap::new(),
        }
    }

    /// Loads the user store from the given JSON path. If the file does not exist,
    /// returns an empty store.
    pub fn load(path: PathBuf) -> Result<Self, AuthError> {
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    users: Vec::new(),
                    failures: HashMap::new(),
                });
            }
            Err(e) => return Err(AuthError::Io(lunar_core::lang::describe_io_error(&e))),
        };

        let users = if content.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str::<Vec<User>>(&content).map_err(|e| AuthError::Io(e.to_string()))?
        };

        Ok(Self {
            path,
            users,
            failures: HashMap::new(),
        })
    }

    fn save(&self) -> Result<(), AuthError> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| AuthError::Io(lunar_core::lang::describe_io_error(&e)))?;
        }
        let data =
            serde_json::to_string_pretty(&self.users).map_err(|e| AuthError::Io(e.to_string()))?;
        let tmp_path = self.path.with_extension("json.tmp");
        std::fs::write(&tmp_path, data)
            .map_err(|e| AuthError::Io(lunar_core::lang::describe_io_error(&e)))?;
        std::fs::rename(&tmp_path, &self.path)
            .map_err(|e| AuthError::Io(lunar_core::lang::describe_io_error(&e)))?;
        Ok(())
    }

    /// Returns a slice of all users in the store.
    pub fn users(&self) -> &[User] {
        &self.users
    }

    /// Returns `true` if there is at least one admin user in the store.
    pub fn has_admin(&self) -> bool {
        self.users.iter().any(|u| u.role == Role::Admin)
    }

    /// Creates and saves a new user with an argon2id hashed password.
    pub fn create_user(
        &mut self,
        username: &str,
        role: Role,
        password: &str,
    ) -> Result<(), AuthError> {
        validate_username(username)?;
        if self.users.iter().any(|u| u.username == username) {
            return Err(AuthError::UserExists);
        }
        validate_password(password)?;

        let salt = SaltString::generate(&mut OsRng);
        let password_hash = Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map_err(|_| AuthError::Hash)?
            .to_string();

        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        self.users.push(User {
            username: username.to_string(),
            role,
            password_hash,
            created_at,
        });

        self.save()?;
        Ok(())
    }

    /// Deletes a user. Returns `AuthError::LastAdmin` if this would leave zero admins.
    pub fn delete_user(&mut self, username: &str) -> Result<(), AuthError> {
        let idx = self
            .users
            .iter()
            .position(|u| u.username == username)
            .ok_or(AuthError::UnknownUser)?;

        if self.users[idx].role == Role::Admin {
            let admin_count = self.users.iter().filter(|u| u.role == Role::Admin).count();
            if admin_count <= 1 {
                return Err(AuthError::LastAdmin);
            }
        }

        self.users.remove(idx);
        self.failures.remove(username);
        self.save()?;
        Ok(())
    }

    /// Changes a user's role. Returns `AuthError::LastAdmin` if demoting would leave zero admins.
    pub fn change_role(&mut self, username: &str, role: Role) -> Result<(), AuthError> {
        let idx = self
            .users
            .iter()
            .position(|u| u.username == username)
            .ok_or(AuthError::UnknownUser)?;

        if self.users[idx].role == Role::Admin && role != Role::Admin {
            let admin_count = self.users.iter().filter(|u| u.role == Role::Admin).count();
            if admin_count <= 1 {
                return Err(AuthError::LastAdmin);
            }
        }

        self.users[idx].role = role;
        self.save()?;
        Ok(())
    }

    /// Updates a user's password with a new argon2id hash and saves the store.
    pub fn change_password(&mut self, username: &str, new_password: &str) -> Result<(), AuthError> {
        let idx = self
            .users
            .iter()
            .position(|u| u.username == username)
            .ok_or(AuthError::UnknownUser)?;

        validate_password(new_password)?;

        let salt = SaltString::generate(&mut OsRng);
        let password_hash = Argon2::default()
            .hash_password(new_password.as_bytes(), &salt)
            .map_err(|_| AuthError::Hash)?
            .to_string();

        self.users[idx].password_hash = password_hash;
        self.failures.remove(username);
        self.save()?;
        Ok(())
    }

    /// Verifies credentials for a user.
    ///
    /// If the user has ≥5 failures and the last failure was < 60s ago, returns `AuthError::LockedOut`.
    /// For unknown users, performs a dummy Argon2 verification to mitigate timing attacks.
    /// On success, resets failure tracking and returns a cloned `User`.
    pub fn verify(&mut self, username: &str, password: &str) -> Result<User, AuthError> {
        if let Some((count, last_failure)) = self.failures.get_mut(username)
            && *count >= 5
            && let Some(instant) = last_failure
        {
            if instant.elapsed() < Duration::from_secs(60) {
                return Err(AuthError::LockedOut);
            } else {
                *count = 0;
                *last_failure = None;
            }
        }

        let Some(user) = self.users.iter().find(|u| u.username == username).cloned() else {
            let hash_str = dummy_hash();
            if let Ok(parsed) = PasswordHash::new(hash_str) {
                let _ = Argon2::default().verify_password(password.as_bytes(), &parsed);
            }
            // Count failures for unknown names too, so lockout behaviour does
            // not reveal which usernames exist.
            self.record_failure(username);
            return Err(AuthError::InvalidCredentials);
        };

        let parsed = PasswordHash::new(&user.password_hash).map_err(|_| AuthError::Hash)?;
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
        {
            self.failures.remove(username);
            Ok(user)
        } else {
            self.record_failure(username);
            Err(AuthError::InvalidCredentials)
        }
    }

    fn record_failure(&mut self, username: &str) {
        // Bound memory if someone sprays random usernames.
        if self.failures.len() >= 1024 && !self.failures.contains_key(username) {
            self.failures
                .retain(|_, (_, t)| t.is_some_and(|i| i.elapsed() < Duration::from_secs(60)));
        }
        let entry = self
            .failures
            .entry(username.to_string())
            .or_insert((0, None));
        entry.0 = entry.0.saturating_add(1);
        entry.1 = Some(Instant::now());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_role_permission_table_all_cells() {
        let permissions = [
            Permission::ViewTelemetry,
            Permission::StartMission,
            Permission::SafetyCommand,
            Permission::FlightControl,
            Permission::MissionEdit,
            Permission::VehicleConfig,
            Permission::AppAdmin,
        ];

        // 1. Admin: all 7 permissions allowed
        for perm in permissions {
            assert!(
                allows(Role::Admin, perm),
                "Admin must be allowed {:?}",
                perm
            );
        }

        // 2. Moderator: ViewTelemetry, StartMission, SafetyCommand allowed; others denied
        for perm in permissions {
            let expected = matches!(
                perm,
                Permission::ViewTelemetry | Permission::StartMission | Permission::SafetyCommand
            );
            assert_eq!(
                allows(Role::Moderator, perm),
                expected,
                "Moderator mismatch for {:?}",
                perm
            );
        }

        // 3. Viewer: ViewTelemetry only; others denied
        for perm in permissions {
            let expected = matches!(perm, Permission::ViewTelemetry);
            assert_eq!(
                allows(Role::Viewer, perm),
                expected,
                "Viewer mismatch for {:?}",
                perm
            );
        }

        // Check role labels
        assert_eq!(Role::Admin.label(), "Yönetici");
        assert_eq!(Role::Moderator.label(), "Moderatör");
        assert_eq!(Role::Viewer.label(), "Seyirci");
    }

    fn temp_test_path(test_name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("lunar_auth_test_{}_{nanos}", test_name));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("users.json")
    }

    #[test]
    fn test_create_and_verify_ok_and_wrong_and_unknown() {
        let path = temp_test_path("create_verify");
        let mut store = UserStore::load(path.clone()).unwrap();
        assert!(!store.has_admin());
        assert!(store.users().is_empty());

        store
            .create_user("pilot_1", Role::Admin, "mypassword123")
            .unwrap();
        assert!(store.has_admin());
        assert_eq!(store.users().len(), 1);

        // Verify ok
        let user = store.verify("pilot_1", "mypassword123").unwrap();
        assert_eq!(user.username, "pilot_1");
        assert_eq!(user.role, Role::Admin);

        // Wrong password -> InvalidCredentials
        let err = store.verify("pilot_1", "wrong_pass_123").unwrap_err();
        assert_eq!(err, AuthError::InvalidCredentials);

        // Unknown user -> InvalidCredentials (same error)
        let err2 = store
            .verify("nonexistent_user", "mypassword123")
            .unwrap_err();
        assert_eq!(err2, AuthError::InvalidCredentials);

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_lockout_after_five_wrong_attempts() {
        let path = temp_test_path("lockout");
        let mut store = UserStore::load(path.clone()).unwrap();
        store
            .create_user("alice", Role::Viewer, "secure_pwd_123")
            .unwrap();

        // 5 wrong attempts
        for _ in 0..5 {
            let err = store.verify("alice", "wrong_attempt").unwrap_err();
            assert_eq!(err, AuthError::InvalidCredentials);
        }

        // 6th attempt (even with right password) -> LockedOut
        let err6 = store.verify("alice", "secure_pwd_123").unwrap_err();
        assert_eq!(err6, AuthError::LockedOut);

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_validation_rejects_weak_password_bad_username_and_duplicate() {
        let path = temp_test_path("validation");
        let mut store = UserStore::load(path.clone()).unwrap();

        // Weak password (< 8 chars)
        let err_weak = store
            .create_user("valid_user", Role::Moderator, "short77")
            .unwrap_err();
        assert_eq!(err_weak, AuthError::WeakPassword);

        // Bad username (< 3 chars)
        let err_short_user = store
            .create_user("ab", Role::Moderator, "valid_pass_123")
            .unwrap_err();
        assert_eq!(err_short_user, AuthError::InvalidUsername);

        // Bad username (> 32 chars)
        let long_name = "a".repeat(33);
        let err_long_user = store
            .create_user(&long_name, Role::Moderator, "valid_pass_123")
            .unwrap_err();
        assert_eq!(err_long_user, AuthError::InvalidUsername);

        // Bad username (invalid characters like space or @)
        let err_invalid_char = store
            .create_user("bad user@name", Role::Moderator, "valid_pass_123")
            .unwrap_err();
        assert_eq!(err_invalid_char, AuthError::InvalidUsername);

        // Valid creation
        store
            .create_user("user.valid_1-test", Role::Moderator, "valid_pass_123")
            .unwrap();

        // Duplicate user rejected
        let err_dup = store
            .create_user("user.valid_1-test", Role::Admin, "another_pass_456")
            .unwrap_err();
        assert_eq!(err_dup, AuthError::UserExists);

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_last_admin_protection() {
        let path = temp_test_path("last_admin");
        let mut store = UserStore::load(path.clone()).unwrap();

        store
            .create_user("admin_boss", Role::Admin, "boss_pass_123")
            .unwrap();

        // Demoting last admin -> LastAdmin
        let err_demote = store
            .change_role("admin_boss", Role::Moderator)
            .unwrap_err();
        assert_eq!(err_demote, AuthError::LastAdmin);

        // Deleting last admin -> LastAdmin
        let err_del = store.delete_user("admin_boss").unwrap_err();
        assert_eq!(err_del, AuthError::LastAdmin);

        // Add second admin
        store
            .create_user("admin_deputy", Role::Admin, "deputy_pass_123")
            .unwrap();

        // Now demoting first admin works
        store.change_role("admin_boss", Role::Moderator).unwrap();

        // Now admin_deputy is the last admin: cannot be deleted
        let err_del2 = store.delete_user("admin_deputy").unwrap_err();
        assert_eq!(err_del2, AuthError::LastAdmin);

        // Promote admin_boss back to Admin
        store.change_role("admin_boss", Role::Admin).unwrap();

        // Now admin_deputy can be deleted
        store.delete_user("admin_deputy").unwrap();
        assert_eq!(store.users().len(), 1);
        assert_eq!(store.users()[0].username, "admin_boss");

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_plain_password_not_in_file_and_debug_redacted() {
        let path = temp_test_path("security_privacy");
        let mut store = UserStore::load(path.clone()).unwrap();

        let secret = "super_classified_plain_pw_999";
        store
            .create_user("secret_agent", Role::Admin, secret)
            .unwrap();

        // Read saved file
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(
            !content.contains(secret),
            "users.json must NEVER contain plain password"
        );

        let user = store.verify("secret_agent", secret).unwrap();
        let debug_str = format!("{:?}", user);
        assert!(
            !debug_str.contains(&user.password_hash),
            "Debug output must not contain password hash"
        );
        assert!(
            debug_str.contains("<redacted>"),
            "Debug output must contain <redacted>"
        );

        // Test change_password
        let new_secret = "new_super_classified_pw_888";
        store.change_password("secret_agent", new_secret).unwrap();
        // Old password no longer works
        assert_eq!(
            store.verify("secret_agent", secret).unwrap_err(),
            AuthError::InvalidCredentials
        );
        // New password works
        assert!(store.verify("secret_agent", new_secret).is_ok());

        // Weak new password rejected
        let err_weak_new = store.change_password("secret_agent", "weak").unwrap_err();
        assert_eq!(err_weak_new, AuthError::WeakPassword);

        // Cleanup
        let _ = std::fs::remove_file(&path);
    }
}
