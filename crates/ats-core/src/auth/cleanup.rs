//! System cleanup: expired sessions, password reset tokens, and throttling windows (ADR 0003 §1,
//! §3).

use jiff::Timestamp;
use sqlx::PgPool;

use crate::auth::password_reset::{self, ResetThrottle};
use crate::auth::sessions;
use crate::auth::throttle::LoginThrottle;
use crate::db::DbError;

/// What one [`purge_expired`] call deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PurgeReport {
    pub sessions: u64,
    pub throttle_windows: u64,
    pub reset_tokens: u64,
    pub reset_windows: u64,
}

/// System scope: deletes every session that expired, every password reset token that expired
/// or was used, and every login or reset throttling window that ended before `now`.
pub async fn purge_expired(pool: &PgPool, now: Timestamp) -> Result<PurgeReport, DbError> {
    Ok(PurgeReport {
        sessions: sessions::purge_expired(pool, now).await?,
        throttle_windows: LoginThrottle::new(pool.clone()).purge_expired(now).await?,
        reset_tokens: password_reset::purge_expired_tokens(pool, now).await?,
        reset_windows: ResetThrottle::new(pool.clone()).purge_expired(now).await?,
    })
}
