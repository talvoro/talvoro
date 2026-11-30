//! Password hashing with Argon2id (spec §7.3, ADR 0003 §2).
//!
//! Hashes are PHC strings with at least OWASP's minimum parameters: 19 MiB of memory,
//! 2 iterations, 1 lane. A stored hash with weaker parameters (or another algorithm) verifies
//! as before and reports [`Verification::needs_rehash`], so sign-in replaces it. When there is
//! no stored hash (unknown organization or user, or a user who has not set a password),
//! [`PasswordHasher::verify`] runs against a fixed dummy hash instead, so every sign-in costs
//! exactly one Argon2id verification.

use std::fmt;
use std::sync::OnceLock;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, SaltString};
use argon2::{Algorithm, Argon2, Params, PasswordHasher as _, PasswordVerifier as _, Version};

/// Memory cost in KiB (19 MiB).
pub const MEMORY_KIB: u32 = 19 * 1024;
/// Iterations.
pub const ITERATIONS: u32 = 2;
/// Lanes.
pub const PARALLELISM: u32 = 1;

/// The outcome of one verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verification {
    /// The password matches the stored hash. Always `false` without a stored hash.
    pub matched: bool,
    /// The stored hash uses weaker parameters or another algorithm than the current policy.
    pub needs_rehash: bool,
}

/// Hashing failed. Carries no part of the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the password could not be hashed")]
pub struct HashingFailed;

/// Hashes and verifies passwords. The production implementation is [`Argon2Passwords`]; tests
/// wrap it to count verifications.
pub trait PasswordHasher: Send + Sync + fmt::Debug {
    /// A new PHC string for `password` with a fresh random salt.
    fn hash(&self, password: &str) -> Result<String, HashingFailed>;

    /// Verifies `password` against `stored`, or against the dummy hash when `stored` is `None`
    /// or unreadable. Runs exactly one Argon2id verification either way.
    fn verify(&self, password: &str, stored: Option<&str>) -> Verification;
}

/// Argon2id with the policy parameters.
pub struct Argon2Passwords {
    /// A hash of a random password, verified when there is no stored hash. Computed on first use.
    dummy: OnceLock<String>,
}

impl fmt::Debug for Argon2Passwords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Argon2Passwords")
    }
}

impl Argon2Passwords {
    pub fn new() -> Self {
        Self {
            dummy: OnceLock::new(),
        }
    }

    fn dummy(&self) -> &str {
        self.dummy.get_or_init(|| {
            let mut secret = [0u8; 32];
            argon2::password_hash::rand_core::RngCore::fill_bytes(&mut OsRng, &mut secret);
            hash_with_policy(&String::from_utf8_lossy(&secret))
                .expect("hashing a random password with the policy parameters")
        })
    }
}

impl Default for Argon2Passwords {
    fn default() -> Self {
        Self::new()
    }
}

impl PasswordHasher for Argon2Passwords {
    fn hash(&self, password: &str) -> Result<String, HashingFailed> {
        hash_with_policy(password)
    }

    fn verify(&self, password: &str, stored: Option<&str>) -> Verification {
        let parsed = stored.and_then(|phc| PasswordHash::new(phc).ok());
        let Some(parsed) = parsed else {
            let dummy = PasswordHash::new(self.dummy()).expect("the dummy hash parses");
            // The result is discarded: there is nothing to match.
            let _ = Argon2::default().verify_password(password.as_bytes(), &dummy);
            return Verification {
                matched: false,
                needs_rehash: false,
            };
        };
        let matched = Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok();
        Verification {
            matched,
            needs_rehash: is_weaker_than_policy(&parsed),
        }
    }
}

fn policy() -> Argon2<'static> {
    let params = Params::new(MEMORY_KIB, ITERATIONS, PARALLELISM, None)
        .expect("the policy parameters are valid");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

fn hash_with_policy(password: &str) -> Result<String, HashingFailed> {
    let salt = SaltString::generate(&mut OsRng);
    policy()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| HashingFailed)
}

fn is_weaker_than_policy(hash: &PasswordHash<'_>) -> bool {
    if hash.algorithm != Algorithm::Argon2id.ident() || hash.version != Some(Version::V0x13.into())
    {
        return true;
    }
    match Params::try_from(hash) {
        Ok(params) => {
            params.m_cost() < MEMORY_KIB
                || params.t_cost() < ITERATIONS
                || params.p_cost() < PARALLELISM
        }
        Err(_) => true,
    }
}

/// The parameters of a stored PHC string: algorithm, memory (KiB), iterations, lanes. `None`
/// when it does not parse.
pub fn parameters(phc: &str) -> Option<(String, u32, u32, u32)> {
    let hash = PasswordHash::new(phc).ok()?;
    let params = Params::try_from(&hash).ok()?;
    Some((
        hash.algorithm.to_string(),
        params.m_cost(),
        params.t_cost(),
        params.p_cost(),
    ))
}

/// A hash with explicit parameters, for tests of the rehash path.
#[cfg(any(test, feature = "test-support"))]
pub fn hash_with_params(
    password: &str,
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> String {
    let params = Params::new(memory_kib, iterations, parallelism, None).expect("valid params");
    let salt = SaltString::generate(&mut OsRng);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes(), &salt)
        .expect("hash")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_argon2id_phc_strings_with_the_policy_parameters() {
        let passwords = Argon2Passwords::new();
        let phc = passwords.hash("correct horse battery").unwrap();
        assert!(phc.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{phc}");
        assert_eq!(parameters(&phc), Some(("argon2id".to_owned(), 19456, 2, 1)));
        let ok = passwords.verify("correct horse battery", Some(&phc));
        assert_eq!(
            ok,
            Verification {
                matched: true,
                needs_rehash: false
            }
        );
        assert!(
            !passwords
                .verify("correct horse batterY", Some(&phc))
                .matched
        );
    }

    #[test]
    fn weaker_hashes_verify_and_ask_for_a_rehash() {
        let passwords = Argon2Passwords::new();
        let weak = hash_with_params("correct horse battery", 8 * 1024, 1, 1);
        let outcome = passwords.verify("correct horse battery", Some(&weak));
        assert!(outcome.matched && outcome.needs_rehash);
    }

    #[test]
    fn a_missing_or_unreadable_hash_never_matches() {
        let passwords = Argon2Passwords::new();
        for stored in [None, Some("not a phc string"), Some("")] {
            let outcome = passwords.verify("anything at all", stored);
            assert!(!outcome.matched, "{stored:?}");
        }
    }
}
