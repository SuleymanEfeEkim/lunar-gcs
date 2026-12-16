//! Control-channel password hashing, verification, interactive setup, and IP lockout.

use std::collections::HashMap;
use std::io::{BufRead, IsTerminal, Write};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::config::{AgentConfig, ConfigError};
use crate::protocol::{AUTH_LOCKOUT_SECS, MAX_AUTH_FAILURES};

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("password cannot be empty")]
    EmptyPassword,
    #[error("passwords do not match")]
    Mismatch,
    #[error("random number generator failed: {0}")]
    Random(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(#[from] ConfigError),
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex_exact<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim();
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn decode_salt_bytes(salt: &str) -> Vec<u8> {
    let trimmed = salt.trim();
    if trimmed.len().is_multiple_of(2)
        && !trimmed.is_empty()
        && trimmed.is_ascii()
        && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
    {
        let mut out = Vec::with_capacity(trimmed.len() / 2);
        for i in (0..trimmed.len()).step_by(2) {
            if let Ok(b) = u8::from_str_radix(&trimmed[i..i + 2], 16) {
                out.push(b);
            }
        }
        if out.len() == trimmed.len() / 2 {
            return out;
        }
    }
    trimmed.as_bytes().to_vec()
}

/// Generate a fresh 16-byte random salt encoded as 32 lowercase hex characters.
pub fn generate_salt_hex() -> Result<String, AuthError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| AuthError::Random(e.to_string()))?;
    Ok(encode_hex(&bytes))
}

/// Compute `SHA-256(salt || password)` encoded as 64 lowercase hex characters.
pub fn hash_password_with_salt(salt: &str, password: &str) -> String {
    let salt_bytes = decode_salt_bytes(salt);
    let mut hasher = Sha256::new();
    hasher.update(&salt_bytes);
    hasher.update(password.as_bytes());
    let digest: [u8; 32] = hasher.finalize().into();
    encode_hex(&digest)
}

/// Generate a new random salt and hash `password`, returning `(salt_hex, sha256_hex)`.
pub fn hash_new_password(password: &str) -> Result<(String, String), AuthError> {
    if password.is_empty() {
        return Err(AuthError::EmptyPassword);
    }
    let salt = generate_salt_hex()?;
    let digest = hash_password_with_salt(&salt, password);
    Ok((salt, digest))
}

/// Verify `candidate` against stored `expected_sha256_hex` and optional `salt` in constant time.
pub fn verify_password(expected_sha256_hex: &str, salt: Option<&str>, candidate: &str) -> bool {
    let Some(expected) = decode_hex_exact::<32>(expected_sha256_hex) else {
        return false;
    };
    let salt_bytes = salt.map(decode_salt_bytes).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&salt_bytes);
    hasher.update(candidate.as_bytes());
    let actual: [u8; 32] = hasher.finalize().into();

    let mut diff = 0u8;
    for (a, b) in expected.iter().zip(actual.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

#[derive(Debug, Clone, Copy)]
struct AttemptState {
    failures: u32,
    locked_until: Option<Instant>,
}

/// Per-IP brute-force limiter: 3 wrong passwords from one IP locks that IP out for 60 s.
#[derive(Debug)]
pub struct IpRateLimiter {
    max_failures: u32,
    lockout: Duration,
    entries: Mutex<HashMap<IpAddr, AttemptState>>,
}

impl Default for IpRateLimiter {
    fn default() -> Self {
        Self::new(MAX_AUTH_FAILURES, Duration::from_secs(AUTH_LOCKOUT_SECS))
    }
}

impl IpRateLimiter {
    pub fn new(max_failures: u32, lockout: Duration) -> Self {
        Self {
            max_failures,
            lockout,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if `ip` is currently locked out.
    pub fn is_blocked(&self, ip: IpAddr, now: Instant) -> bool {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(state) = guard.get(&ip).copied()
            && let Some(until) = state.locked_until
        {
            if now < until {
                return true;
            }
            guard.remove(&ip);
        }
        false
    }

    /// Record a failed auth attempt for `ip`. Returns `true` if this attempt triggered a lockout.
    pub fn record_failure(&self, ip: IpAddr, now: Instant) -> bool {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len() >= 1024 {
            guard.retain(|_, s| s.locked_until.is_some_and(|u| now < u) || s.failures > 0);
            if guard.len() >= 1024 {
                guard.clear();
            }
        }
        let entry = guard.entry(ip).or_insert(AttemptState {
            failures: 0,
            locked_until: None,
        });
        if let Some(until) = entry.locked_until
            && now >= until
        {
            entry.failures = 0;
            entry.locked_until = None;
        }
        entry.failures = entry.failures.saturating_add(1);
        if entry.failures >= self.max_failures {
            entry.failures = 0;
            entry.locked_until = Some(now + self.lockout);
            return true;
        }
        false
    }

    /// Clear failure state for `ip` after a successful login.
    pub fn record_success(&self, ip: IpAddr) {
        let mut guard = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.remove(&ip);
    }
}

#[cfg(unix)]
struct EchoGuard {
    active: bool,
}

#[cfg(unix)]
impl EchoGuard {
    fn disable_if_tty() -> Self {
        if std::io::stdin().is_terminal() {
            let ok = std::process::Command::new("stty")
                .arg("-echo")
                .status()
                .is_ok_and(|s| s.success());
            Self { active: ok }
        } else {
            Self { active: false }
        }
    }
}

#[cfg(unix)]
impl Drop for EchoGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = std::process::Command::new("stty").arg("echo").status();
            eprintln!();
        }
    }
}

#[cfg(not(unix))]
struct EchoGuard;

#[cfg(not(unix))]
impl EchoGuard {
    fn disable_if_tty() -> Self {
        let _ = std::io::stdin().is_terminal();
        Self
    }
}

fn read_password_line(prompt: &str) -> Result<String, AuthError> {
    let mut err_out = std::io::stderr();
    write!(err_out, "{prompt}")?;
    err_out.flush()?;

    let _guard = EchoGuard::disable_if_tty();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    Ok(line)
}

/// Prompt twice for a new password and write `password_salt` + `password_sha256` to `config_path`.
pub fn set_password_interactive(config_path: &Path) -> Result<(), AuthError> {
    let first = read_password_line("New password: ")?;
    if first.is_empty() {
        return Err(AuthError::EmptyPassword);
    }
    let second = read_password_line("Confirm password: ")?;
    if first != second {
        return Err(AuthError::Mismatch);
    }

    let (salt, digest) = hash_new_password(&first)?;
    let mut cfg = AgentConfig::load_or_init(config_path)?;
    cfg.password_salt = Some(salt);
    cfg.password_sha256 = Some(digest);
    cfg.save_file(config_path)?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_and_verify() {
        let (salt, digest) = hash_new_password("hunter2").unwrap();
        assert_eq!(salt.len(), 32);
        assert_eq!(digest.len(), 64);
        assert!(verify_password(&digest, Some(&salt), "hunter2"));
        assert!(!verify_password(&digest, Some(&salt), "hunter3"));
        assert!(!verify_password(&digest, None, "hunter2"));
        assert!(!verify_password("not-hex", Some(&salt), "hunter2"));
    }

    #[test]
    fn empty_password_is_rejected() {
        assert!(matches!(
            hash_new_password(""),
            Err(AuthError::EmptyPassword)
        ));
    }

    #[test]
    fn rate_limiter_blocks_after_three_failures_for_60s() {
        let limiter = IpRateLimiter::default();
        let ip: IpAddr = "192.168.1.50".parse().unwrap();
        let t0 = Instant::now();

        assert!(!limiter.is_blocked(ip, t0));
        assert!(!limiter.record_failure(ip, t0));
        assert!(!limiter.is_blocked(ip, t0));
        assert!(!limiter.record_failure(ip, t0 + Duration::from_secs(1)));
        assert!(!limiter.is_blocked(ip, t0 + Duration::from_secs(1)));
        assert!(limiter.record_failure(ip, t0 + Duration::from_secs(2)));
        assert!(limiter.is_blocked(ip, t0 + Duration::from_secs(10)));
        assert!(limiter.is_blocked(ip, t0 + Duration::from_secs(61)));
        assert!(!limiter.is_blocked(ip, t0 + Duration::from_secs(62)));
    }
}
