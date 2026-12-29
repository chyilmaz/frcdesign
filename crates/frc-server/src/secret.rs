//! Passwords, tokens and codes. The server never stores one of them, only hashes.

use crate::{Result, refuse};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::getrandom(&mut bytes).expect("the system has no randomness");
    bytes
}

/// 256 random bits for a session
pub fn token() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random::<32>())
}

/// 100 random bits that a person can type: groups of five, without letters that look like numbers
pub fn code() -> String {
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let letters: Vec<u8> = random::<20>().iter().map(|b| LETTERS[(b & 31) as usize]).collect();
    letters.chunks(5).map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>().join("-")
}

/// Tokens and codes are random and long, so a fast hash is enough. Only hashes are compared: the time of a comparison
/// tells nothing about the secret.
pub fn hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A person can type a code with small letters and with or without lines
pub fn hash_code(code: &str) -> String {
    hash(&code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect::<String>())
}

/// One at a time, because each one needs 19 MB and a complete processor
static ONE: Mutex<()> = Mutex::new(());

pub fn check_new_password(password: &str) -> Result<()> {
    match password.chars().count() {
        10..=200 => Ok(()),
        0..10 => refuse(400, "password", "the password needs at least 10 characters"),
        _ => refuse(400, "password", "the password is too long"),
    }
}

pub fn hash_password(password: &str) -> String {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let salt = SaltString::encode_b64(&random::<16>()).expect("16 bytes are a correct salt");
    Argon2::default().hash_password(password.as_bytes(), &salt).expect("the standard values are correct").to_string()
}

/// Without an account it takes the same time, so the answer does not tell which accounts exist
pub fn right_password(password: &str, stored: Option<&str>) -> bool {
    static NOBODY: OnceLock<String> = OnceLock::new();
    let nobody = NOBODY.get_or_init(|| hash_password(&token()));
    if password.len() > 1000 {
        return false;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let right = PasswordHash::new(stored.unwrap_or(nobody)).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok());
    right && stored.is_some()
}

const WINDOW: Duration = Duration::from_secs(15 * 60);

/// Counts attempts with passwords and codes. An attempt counts before it is examined, so many at the same time do not help.
#[derive(Default)]
pub struct Limiter(Mutex<HashMap<String, (u32, Instant)>>);

impl Limiter {
    /// `limits` has names and the most attempts in 15 minutes
    pub fn attempt(&self, limits: &[(String, u32)]) -> Result<()> {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|_, (_, since)| since.elapsed() < WINDOW);
        if limits.iter().any(|(name, most)| all.get(name).is_some_and(|(n, _)| n >= most)) || all.len() > 100_000 {
            return refuse(429, "too_many", "too many attempts; wait 15 minutes");
        }
        for (name, _) in limits {
            all.entry(name.clone()).or_insert((0, Instant::now())).0 += 1;
        }
        Ok(())
    }

    /// A correct attempt does not count
    pub fn right(&self, limits: &[(String, u32)]) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for (name, _) in limits {
            if let Some((n, _)) = all.get_mut(name) {
                *n = n.saturating_sub(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_and_codes() {
        let stored = hash_password("correct horse");
        assert!(stored.starts_with("$argon2id$") && stored != hash_password("correct horse"));
        assert!(right_password("correct horse", Some(&stored)) && !right_password("correct horsf", Some(&stored)) && !right_password("correct horse", None));
        let code = code();
        assert_eq!(code.len(), 23);
        assert_eq!(hash_code(&code), hash_code(&code.to_lowercase().replace('-', " ")));
        assert_ne!(token(), token());
    }

    #[test]
    fn the_limit_stops_attempts_and_forgives_correct_ones() {
        let (l, who) = (Limiter::default(), [("a".to_owned(), 3)]);
        for _ in 0..10 {
            l.attempt(&who).unwrap();
            l.right(&who);
        }
        (0..3).for_each(|_| l.attempt(&who).unwrap());
        assert_eq!(l.attempt(&who).unwrap_err().status, 429);
        l.attempt(&[("b".to_owned(), 3)]).unwrap();
    }
}
