//! API keys (spec §5.5, §7.7; ADR 0003 §4).
//!
//! A key is `tlv_<key_id>_<secret>`:
//!
//! - `key_id`: 10 random bytes as 16 lowercase base32 characters (RFC 4648, no padding). Public:
//!   safe in logs and on screen, and `tlv_<key_id>` is the key's display prefix.
//! - `secret`: 32 random bytes as 52 lowercase base32 characters.
//!
//! So every key matches `tlv_[a-z2-7]{16}_[a-z2-7]{52}`. The full key is shown once, at
//! creation; only the SHA-256 of the secret's bytes is stored. [`authenticate`] is the
//! system-scope lookup of ADR 0003 §1: it finds the row by its key ID, compares the hashes in
//! constant time, refuses a revoked or expired key, records the use at most once per minute, and
//! hands out the [`TenantScope`] that opens tenant transactions.

use std::fmt;
use std::time::Duration;

use argon2::password_hash::rand_core::{OsRng, RngCore};
use jiff::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use crate::db::DbError;
use crate::ids::{ApiKeyId, BusinessUnitId, OrganizationId, UserId};
use crate::repo::{from_micros, micros};
use crate::tenancy::{SystemTx, TenantScope, TenantTx};

/// The fixed prefix of every key, so secret scanners and log redaction recognize one.
pub const PREFIX: &str = "tlv_";
/// The bytes of a key ID.
const KEY_ID_BYTES: usize = 10;
/// The bytes of a secret.
const SECRET_BYTES: usize = 32;
/// The base32 length of a key ID.
pub const KEY_ID_LEN: usize = 16;
/// The base32 length of a secret.
pub const SECRET_LEN: usize = 52;
/// The use of a key is recorded at most once per this interval, to avoid a write per request.
pub const LAST_USED_INTERVAL: Duration = Duration::from_secs(60);

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// RFC 4648 base32, lowercase, without padding.
fn base32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for &byte in bytes {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

/// The bytes of lowercase base32 `text` of exactly `N` bytes, in its one canonical spelling (the
/// unused low bits of the last character are zero); `None` otherwise.
fn from_base32<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = Vec::with_capacity(N);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for c in text.bytes() {
        let value = ALPHABET.iter().position(|&a| a == c)? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
        buffer &= (1 << bits) - 1;
    }
    if buffer != 0 {
        return None;
    }
    let bytes: [u8; N] = out.try_into().ok()?;
    (base32(&bytes) == text).then_some(bytes)
}

/// A full API key. `Debug` and `Display` never show the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKeyToken {
    key_id: String,
    secret: [u8; SECRET_BYTES],
    encoded: String,
}

impl ApiKeyToken {
    /// A new key from the operating system's random source.
    pub fn generate() -> Self {
        let mut key_id = [0u8; KEY_ID_BYTES];
        OsRng.fill_bytes(&mut key_id);
        let mut secret = [0u8; SECRET_BYTES];
        OsRng.fill_bytes(&mut secret);
        let key_id = base32(&key_id);
        let encoded = format!("{PREFIX}{key_id}_{}", base32(&secret));
        Self {
            key_id,
            secret,
            encoded,
        }
    }

    /// Parses a presented key. Anything but `tlv_[a-z2-7]{16}_[a-z2-7]{52}` in its canonical
    /// spelling is `None`.
    pub fn parse(value: &str) -> Option<Self> {
        let rest = value.strip_prefix(PREFIX)?;
        let (key_id, secret) = rest.split_once('_')?;
        if key_id.len() != KEY_ID_LEN || secret.len() != SECRET_LEN {
            return None;
        }
        from_base32::<KEY_ID_BYTES>(key_id)?;
        let secret = from_base32::<SECRET_BYTES>(secret)?;
        Some(Self {
            key_id: key_id.to_owned(),
            secret,
            encoded: value.to_owned(),
        })
    }

    /// The public key ID.
    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// `tlv_<key_id>`: identifies the key and cannot authenticate.
    pub fn display_prefix(&self) -> String {
        display_prefix(&self.key_id)
    }

    /// The SHA-256 of the secret's bytes, the only form stored.
    pub fn secret_hash(&self) -> [u8; 32] {
        Sha256::digest(self.secret).into()
    }

    /// The full key. Return it to the creator once; never log or store it.
    pub fn expose(&self) -> &str {
        &self.encoded
    }
}

impl fmt::Debug for ApiKeyToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ApiKeyToken({PREFIX}{}_[REDACTED])", self.key_id)
    }
}

/// `tlv_<key_id>`.
pub fn display_prefix(key_id: &str) -> String {
    format!("{PREFIX}{key_id}")
}

/// A grant as stored: `grant_role` and `business_unit_id`.
pub(crate) fn grant_columns(grant: &ApiKeyGrant) -> (&'static str, Option<Uuid>) {
    match *grant {
        ApiKeyGrant::OrganizationAdmin => ("admin", None),
        ApiKeyGrant::BusinessUnit {
            business_unit_id,
            role,
        } => (role.as_str(), Some(business_unit_id.as_uuid())),
    }
}

/// The grant of stored columns, or `None` for a combination the table refuses.
pub(crate) fn grant_from_columns(role: &str, unit: Option<Uuid>) -> Option<ApiKeyGrant> {
    match (role, unit) {
        ("admin", None) => Some(ApiKeyGrant::OrganizationAdmin),
        (role, Some(unit)) => Some(ApiKeyGrant::BusinessUnit {
            business_unit_id: BusinessUnitId::from_uuid(unit),
            role: BusinessUnitRole::parse(role)?,
        }),
        _ => None,
    }
}

/// An authenticated API key: who the caller is and the scope to open tenant transactions with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiKeyPrincipal {
    pub scope: TenantScope,
    pub api_key_id: ApiKeyId,
    pub grant: ApiKeyGrant,
    /// The user who created the key. The key keeps working when that user is deactivated.
    pub created_by: UserId,
}

impl ApiKeyPrincipal {
    pub fn organization_id(&self) -> OrganizationId {
        self.scope.organization_id()
    }
}

const FIND: &str = "\
SELECT id, organization_id, secret_hash, grant_role, business_unit_id, created_by,
       (extract(epoch FROM expires_at) * 1000000)::bigint AS expires_at,
       revoked_at IS NOT NULL AS revoked
FROM api_keys
WHERE key_id = $1";

const TOUCH: &str = "\
UPDATE api_keys SET last_used_at = to_timestamp($3::float8 / 1000000)
WHERE organization_id = $1 AND id = $2 AND revoked_at IS NULL
  AND (last_used_at IS NULL
       OR last_used_at <= to_timestamp($3::float8 / 1000000) - $4::float8 * interval '1 second')";

/// System scope: the principal of `presented`, the value of an `Authorization: Bearer` header,
/// if it is a well-formed key whose row exists, whose secret matches, and that is neither
/// revoked nor expired at `now` and holds a supported grant. Every
/// other case is `None` so invalid and unsupported keys get the same `401`. This lookup
/// writes nothing: usage is recorded only after the request accepts the principal.
pub async fn resolve(
    pool: &PgPool,
    presented: &str,
    now: Timestamp,
) -> Result<Option<ApiKeyPrincipal>, DbError> {
    let Some(token) = ApiKeyToken::parse(presented) else {
        return Ok(None);
    };
    let mut tx = SystemTx::begin(pool).await?;
    let row = sqlx::query(FIND)
        .bind(token.key_id())
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stored: Vec<u8> = row.try_get("secret_hash")?;
    let matches: bool = stored.ct_eq(&token.secret_hash()[..]).into();
    let revoked: bool = row.try_get("revoked")?;
    let expires_at: Option<i64> = row.try_get("expires_at")?;
    let expired = expires_at.is_some_and(|at| now >= from_micros(at));
    if !matches || revoked || expired {
        return Ok(None);
    }
    let role: String = row.try_get("grant_role")?;
    let Some(grant) = grant_from_columns(&role, row.try_get("business_unit_id")?) else {
        return Ok(None);
    };
    // Both editions use the same allowlist. A stored unsupported grant cannot authenticate.
    if !matches!(
        grant,
        ApiKeyGrant::OrganizationAdmin
            | ApiKeyGrant::BusinessUnit {
                role: BusinessUnitRole::Recruiter
                    | BusinessUnitRole::HiringManager
                    | BusinessUnitRole::Interviewer,
                ..
            }
    ) {
        return Ok(None);
    }
    let api_key_id = ApiKeyId::from_uuid(row.try_get("id")?);
    let organization_id = OrganizationId::from_uuid(row.try_get("organization_id")?);
    tx.commit().await?;
    Ok(Some(ApiKeyPrincipal {
        scope: TenantScope::new(organization_id),
        api_key_id,
        grant,
        created_by: UserId::from_uuid(row.try_get("created_by")?),
    }))
}

/// Records a use of an accepted key, at most once per minute. PostgreSQL rechecks the
/// predicate after a concurrent update to the key row.
pub async fn record_use(
    pool: &PgPool,
    key: &ApiKeyPrincipal,
    now: Timestamp,
) -> Result<(), DbError> {
    let mut tx = TenantTx::begin(pool, &key.scope).await?;
    sqlx::query(TOUCH)
        .bind(key.organization_id().as_uuid())
        .bind(key.api_key_id.as_uuid())
        .bind(micros(now))
        .bind(LAST_USED_INTERVAL.as_secs() as f64)
        .execute(tx.conn())
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Authenticates a request where the key can be accepted immediately and records its use.
pub async fn authenticate(
    pool: &PgPool,
    presented: &str,
    now: Timestamp,
) -> Result<Option<ApiKeyPrincipal>, DbError> {
    let key = resolve(pool, presented, now).await?;
    if let Some(key) = &key {
        record_use(pool, key, now).await?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use super::*;
    use crate::auth::OrgRole;
    use crate::auth::permissions::{AuthError, Permissions, UnitPermission};

    fn shaped(key: &str) -> bool {
        let Some(rest) = key.strip_prefix("tlv_") else {
            return false;
        };
        let Some((id, secret)) = rest.split_once('_') else {
            return false;
        };
        let lower32 = |s: &str| s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'));
        id.len() == 16 && secret.len() == 52 && lower32(id) && lower32(secret)
    }

    #[test]
    fn generated_keys_match_the_documented_shape_and_round_trip() {
        for _ in 0..64 {
            let token = ApiKeyToken::generate();
            assert!(shaped(token.expose()), "{}", token.expose());
            assert_eq!(token.display_prefix(), format!("tlv_{}", token.key_id()));
            let parsed = ApiKeyToken::parse(token.expose()).unwrap();
            assert_eq!(parsed.secret_hash(), token.secret_hash());
            assert_eq!(parsed.key_id(), token.key_id());
        }
        assert_ne!(
            ApiKeyToken::generate().secret_hash(),
            ApiKeyToken::generate().secret_hash()
        );
    }

    #[test]
    fn debug_never_shows_the_secret() {
        let token = ApiKeyToken::generate();
        let shown = format!("{token:?}");
        let secret = token.expose().rsplit('_').next().unwrap();
        assert!(!shown.contains(secret), "{shown}");
        assert!(shown.contains(token.key_id()), "{shown}");
    }

    #[test]
    fn base32_follows_rfc_4648() {
        // RFC 4648 §10, lowercase and without padding.
        for (input, expected) in [
            ("", ""),
            ("f", "my"),
            ("fo", "mzxq"),
            ("foo", "mzxw6"),
            ("foob", "mzxw6yq"),
            ("fooba", "mzxw6ytb"),
            ("foobar", "mzxw6ytboi"),
        ] {
            assert_eq!(base32(input.as_bytes()), expected);
        }
    }

    #[test]
    fn malformed_keys_are_refused() {
        let good = ApiKeyToken::generate();
        let (id, secret) = good.expose()["tlv_".len()..].split_once('_').unwrap();
        for bad in [
            String::new(),
            "tlv_".to_owned(),
            format!("TLV_{id}_{secret}"),
            format!("tlv_{}_{secret}", id.to_uppercase()),
            format!("tlv_{id}{secret}"),
            format!("tlv_{id}_{secret}a"),
            format!("tlv_{}_{secret}", &id[1..]),
            format!("tlv_{id}_{}", &secret[1..]),
            format!("tlv_{id}_{}1", &secret[..51]),
            format!("xyz_{id}_{secret}"),
            format!(" tlv_{id}_{secret}"),
        ] {
            assert!(ApiKeyToken::parse(&bad).is_none(), "{bad}");
        }
        // The last secret character carries 4 unused bits: only the spelling with them zero
        // parses, so one secret has exactly one accepted key.
        let last = secret.as_bytes()[51];
        let position = ALPHABET.iter().position(|&a| a == last).unwrap();
        let other = ALPHABET[position ^ 1] as char;
        assert!(ApiKeyToken::parse(&format!("tlv_{id}_{}{other}", &secret[..51])).is_none());
    }

    #[test]
    fn grants_round_trip_through_their_columns() {
        let unit = BusinessUnitId::new();
        let mut grants = vec![ApiKeyGrant::OrganizationAdmin];
        grants.extend(BusinessUnitRole::ALL.map(|role| ApiKeyGrant::BusinessUnit {
            business_unit_id: unit,
            role,
        }));
        for grant in grants {
            let (role, unit) = grant_columns(&grant);
            assert_eq!(grant_from_columns(role, unit), Some(grant));
        }
        assert_eq!(grant_from_columns("admin", Some(Uuid::new_v4())), None);
        assert_eq!(grant_from_columns("recruiter", None), None);
        assert_eq!(grant_from_columns("owner", Some(Uuid::new_v4())), None);
    }

    proptest! {
        /// A business unit key sees no unit but its own (spec §11 S8a AC 2): any other unit of
        /// its organization answers `404` like one of another organization, whatever the
        /// permission; in its own unit it is `403` exactly when its role lacks the permission.
        /// Users and organization-wide keys are never hidden from a unit of their organization.
        #[test]
        fn a_unit_key_is_confined_to_its_unit(
            role in prop::sample::select(BusinessUnitRole::ALL.to_vec()),
            permission in prop::sample::select(UnitPermission::ALL.to_vec()),
            same in any::<bool>(),
        ) {
            let own = BusinessUnitId::new();
            let asked = if same { own } else { BusinessUnitId::new() };
            let key = Permissions::for_api_key(&ApiKeyGrant::BusinessUnit {
                business_unit_id: own,
                role,
            });
            let expected = if !same {
                Err(AuthError::NotFound)
            } else if key.has_in(own, permission) {
                Ok(())
            } else {
                Err(AuthError::Forbidden)
            };
            prop_assert_eq!(key.require_in(asked, permission), expected);
            let member = Permissions::for_user(OrgRole::Member, &BTreeMap::from([(own, role)]));
            prop_assert_ne!(member.require_in(asked, permission), Err(AuthError::NotFound));
            let admin_key = Permissions::for_api_key(&ApiKeyGrant::OrganizationAdmin);
            prop_assert_eq!(admin_key.require_in(asked, permission), Ok(()));
        }

        /// Every 10- and 32-byte value has exactly one base32 spelling, and it decodes back.
        #[test]
        fn base32_round_trips(id in any::<[u8; 10]>(), secret in any::<[u8; 32]>()) {
            prop_assert_eq!(from_base32::<10>(&base32(&id)), Some(id));
            prop_assert_eq!(from_base32::<32>(&base32(&secret)), Some(secret));
            prop_assert_eq!(base32(&id).len(), KEY_ID_LEN);
            prop_assert_eq!(base32(&secret).len(), SECRET_LEN);
        }

        /// Arbitrary text never parses unless it has the key's exact shape.
        #[test]
        fn only_shaped_text_parses(text in "(tlv_)?[a-z2-7_A-Z0-9]{0,80}") {
            if ApiKeyToken::parse(&text).is_some() {
                prop_assert!(shaped(&text), "{}", text);
            }
        }
    }
}
