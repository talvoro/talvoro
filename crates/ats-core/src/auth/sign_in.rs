//! Password sign-in (spec §7.3, ADR 0003 §2-§3).
//!
//! 1. Login throttling reserves one failure for the (slug, email) pair and the client IP; when
//!    either is full the attempt stops with [`SignInError::RateLimited`] before any lookup or
//!    verification.
//! 2. System scope looks the account up by organization slug and email.
//! 3. Exactly one Argon2id verification runs: against the stored hash, or the dummy hash when
//!    the organization or user does not exist or has no password.
//! 4. Unknown slug, unknown email, wrong password, deactivated user, and user without a password
//!    all end in the same [`SignInError::InvalidCredentials`], and keep their reservation as a
//!    failure.
//! 5. On success a tenant transaction stores the new session, records the sign-in, and replaces
//!    a hash with weaker parameters; the pair's failures are cleared.

use std::net::IpAddr;
use std::sync::Arc;

use jiff::Timestamp;
use sqlx::{PgPool, Row};

use crate::auth::password::PasswordHasher;
use crate::auth::sessions::{SessionPrincipal, SessionToken, expiries};
use crate::auth::throttle::{AttemptKeys, LoginThrottle, ThrottleLimit};
use crate::auth::validate::{normalize_email, normalize_slug};
use crate::auth::{OrgRole, SessionSettings, UserStatus};
use crate::db::DbError;
use crate::ids::{OrganizationId, SessionId, UserId};
use crate::repo;
use crate::repo::sessions::NewSession;
use crate::secret::Secret;
use crate::tenancy::{SystemTx, TenantScope, TenantTx};

/// A sign-in attempt. The password never leaves its [`Secret`].
#[derive(Debug)]
pub struct SignInAttempt {
    pub organization_slug: String,
    pub email: String,
    pub password: Secret<String>,
    pub client_ip: IpAddr,
}

/// Why a sign-in failed. Carries IDs only, safe to log.
#[derive(Debug, thiserror::Error)]
pub enum SignInError {
    /// One outcome for every credential failure. The IDs are known only for the cases where the
    /// organization or user exists; they are for the server log, never for the response.
    #[error("invalid credentials")]
    InvalidCredentials {
        organization_id: Option<OrganizationId>,
        user_id: Option<UserId>,
    },
    /// Too many failed attempts in this window. The password was not verified.
    #[error("too many sign-in attempts")]
    RateLimited {
        limit: ThrottleLimit,
        retry_after: std::time::Duration,
    },
    #[error("hashing the password failed")]
    Hashing,
    #[error(transparent)]
    Database(#[from] DbError),
}

/// A successful sign-in: the new session's token (for the cookie only) and its principal.
#[derive(Debug)]
pub struct SignedIn {
    pub token: SessionToken,
    pub principal: SessionPrincipal,
    /// Whether the stored hash was replaced with one at the current parameters.
    pub rehashed: bool,
}

/// What sign-in needs from the API's state.
#[derive(Debug, Clone)]
pub struct SignInService {
    pool: PgPool,
    throttle: LoginThrottle,
    passwords: Arc<dyn PasswordHasher>,
    sessions: SessionSettings,
}

/// The account a slug and email name, read in system scope.
struct Account {
    organization_id: OrganizationId,
    user_id: Option<UserId>,
    password_hash: Option<String>,
    status: Option<UserStatus>,
    org_role: Option<OrgRole>,
}

const FIND_ACCOUNT: &str = "\
SELECT o.id AS organization_id, u.id AS user_id, u.password_hash, u.status, u.org_role
FROM organizations o
LEFT JOIN users u ON u.organization_id = o.id AND u.email = $2
WHERE o.slug = $1";

impl SignInService {
    pub fn new(
        pool: PgPool,
        passwords: Arc<dyn PasswordHasher>,
        sessions: SessionSettings,
    ) -> Self {
        Self {
            throttle: LoginThrottle::new(pool.clone()),
            pool,
            passwords,
            sessions,
        }
    }

    /// Signs in at `now`.
    pub async fn sign_in(
        &self,
        attempt: SignInAttempt,
        now: Timestamp,
    ) -> Result<SignedIn, SignInError> {
        let slug = normalize_slug(&attempt.organization_slug);
        let email = normalize_email(&attempt.email);
        let keys = AttemptKeys::new(&slug, &email, attempt.client_ip);
        let reservation = match self.throttle.reserve(keys, now).await? {
            Ok(reservation) => reservation,
            Err(throttled) => {
                return Err(SignInError::RateLimited {
                    limit: throttled.limit,
                    retry_after: throttled.retry_after,
                });
            }
        };

        let account = find_account(&self.pool, &slug, &email).await?;
        let stored = account.as_ref().and_then(|a| a.password_hash.clone());
        let passwords = self.passwords.clone();
        let password = attempt.password;
        let (verification, password) = tokio::task::spawn_blocking(move || {
            let verification = passwords.verify(password.expose(), stored.as_deref());
            (verification, password)
        })
        .await
        .map_err(|_| SignInError::Hashing)?;

        let (organization_id, user_id, org_role) = match account {
            Some(Account {
                organization_id,
                user_id: Some(user_id),
                status: Some(UserStatus::Active),
                org_role: Some(org_role),
                ..
            }) if verification.matched => (organization_id, user_id, org_role),
            other => {
                return Err(SignInError::InvalidCredentials {
                    organization_id: other.as_ref().map(|a| a.organization_id),
                    user_id: other.and_then(|a| a.user_id),
                });
            }
        };

        // Replace a hash with weaker parameters while the password is at hand. A failed rehash
        // does not fail the sign-in: the stored hash still works.
        let new_hash = if verification.needs_rehash {
            let passwords = self.passwords.clone();
            tokio::task::spawn_blocking(move || passwords.hash(password.expose()).ok())
                .await
                .ok()
                .flatten()
        } else {
            None
        };

        let scope = TenantScope::new(organization_id);
        let (token, session_id) = start_session(
            &self.pool,
            scope,
            user_id,
            now,
            &self.sessions,
            new_hash.as_deref(),
        )
        .await?;
        self.throttle.succeeded(reservation).await?;
        Ok(SignedIn {
            token,
            principal: SessionPrincipal {
                scope,
                session_id,
                user_id,
                org_role,
            },
            rehashed: new_hash.is_some(),
        })
    }
}

/// System scope: the organization of `slug` and, if it has one, its user with `email`.
async fn find_account(pool: &PgPool, slug: &str, email: &str) -> Result<Option<Account>, DbError> {
    let mut tx = SystemTx::begin(pool).await?;
    let row = sqlx::query(FIND_ACCOUNT)
        .bind(slug)
        .bind(email)
        .fetch_optional(tx.conn())
        .await?;
    tx.commit().await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let user_id: Option<uuid::Uuid> = row.try_get("user_id")?;
    let status: Option<String> = row.try_get("status")?;
    let role: Option<String> = row.try_get("org_role")?;
    Ok(Some(Account {
        organization_id: OrganizationId::from_uuid(row.try_get("organization_id")?),
        user_id: user_id.map(UserId::from_uuid),
        password_hash: row.try_get("password_hash")?,
        status: status.as_deref().and_then(UserStatus::parse),
        org_role: role.as_deref().and_then(OrgRole::parse),
    }))
}

/// Stores the session of a successful sign-in in the user's own tenant transaction.
async fn start_session(
    pool: &PgPool,
    scope: TenantScope,
    user_id: UserId,
    now: Timestamp,
    settings: &SessionSettings,
    new_hash: Option<&str>,
) -> Result<(SessionToken, SessionId), DbError> {
    let token = SessionToken::generate();
    let (idle_expires_at, absolute_expires_at) = expiries(now, now, settings);
    let session = NewSession {
        id: SessionId::new(),
        user_id,
        token_hash: token.hash(),
        created_at: now,
        idle_expires_at,
        absolute_expires_at,
    };
    let mut tx = TenantTx::begin(pool, &scope).await?;
    repo::sessions::create(&mut tx, &session).await?;
    repo::users::record_sign_in(&mut tx, user_id, now, new_hash).await?;
    tx.commit().await?;
    Ok((token, session.id))
}
