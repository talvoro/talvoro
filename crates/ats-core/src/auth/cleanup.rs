//! System cleanup: expired sessions, password reset tokens, throttling windows (ADR 0003 §1,
//! §3), and expired or used privacy portal links and expired portal sessions (ADR 0004 §6).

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
    pub portal_links: u64,
    pub portal_sessions: u64,
}

/// System scope: deletes every session that expired, every password reset token that expired
/// or was used, every login or reset throttling window that ended before `now` (the portal link
/// counters share the reset windows), every portal link that expired or was used, and every
/// portal session that expired.
pub async fn purge_expired(pool: &PgPool, now: Timestamp) -> Result<PurgeReport, DbError> {
    Ok(PurgeReport {
        sessions: sessions::purge_expired(pool, now).await?,
        throttle_windows: LoginThrottle::new(pool.clone()).purge_expired(now).await?,
        reset_tokens: password_reset::purge_expired_tokens(pool, now).await?,
        reset_windows: ResetThrottle::new(pool.clone()).purge_expired(now).await?,
        portal_links: crate::portal::links::purge_expired(pool, now).await?,
        portal_sessions: crate::portal::sessions::purge_expired(pool, now).await?,
    })
}
