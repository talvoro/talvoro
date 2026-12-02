//! Portal sessions (consent and privacy spec §7.3, decision P9; ADR 0004 §6).
//!
//! The browser holds the session token in the `__Host-talvoro_portal` cookie; the table stores
//! only its SHA-256. A session belongs to one candidate, ends 2 hours after it was opened and
//! after 30 minutes without use, both on the injectable clock, and ends at once when its
//! candidate is anonymized. [`authenticate`] is the system-scope lookup: it hands out the
//! [`PortalPrincipal`] and the tenant scope portal handlers open their transactions with.

use jiff::Timestamp;
use sqlx::{PgPool, Row};

use crate::ai::clock;
use crate::auth::sessions::SessionToken;
use crate::db::DbError;
use crate::ids::{BusinessUnitId, CandidateId, OrganizationId, PortalSessionId};
use crate::portal::links::{expiries, timestamp};
use crate::portal::{EXTEND_INTERVAL, PortalPrincipal};
use crate::repo;
use crate::repo::micros;
use crate::tenancy::{SystemTx, TenantScope, TenantTx};

const FIND: &str = "\
SELECT s.id, s.organization_id, s.business_unit_id, s.candidate_id, s.evidence_message_id,
       (extract(epoch FROM s.created_at) * 1000000)::bigint AS created_at,
       (extract(epoch FROM s.last_seen_at) * 1000000)::bigint AS last_seen_at,
       (extract(epoch FROM s.idle_expires_at) * 1000000)::bigint AS idle_expires_at,
       (extract(epoch FROM s.absolute_expires_at) * 1000000)::bigint AS absolute_expires_at,
       c.anonymized_at IS NOT NULL AS anonymized
FROM portal_sessions s
JOIN candidates c
  ON c.organization_id = s.organization_id AND c.business_unit_id = s.business_unit_id
 AND c.id = s.candidate_id
WHERE s.token_sha256 = $1";

const EXTEND: &str = "\
UPDATE portal_sessions
SET last_seen_at = to_timestamp($2::float8 / 1000000),
    idle_expires_at = to_timestamp($3::float8 / 1000000)
WHERE id = $1";

const DELETE: &str = "DELETE FROM portal_sessions WHERE id = $1";

const PURGE: &str =
    "DELETE FROM portal_sessions WHERE idle_expires_at <= to_timestamp($1::float8 / 1000000)";

/// System scope: the portal session of `token`, if it exists, has not expired at `now`, and its
/// candidate is not anonymized. An expired session, or one of an anonymized candidate, is
/// deleted. The idle expiry moves to `now` plus 30 minutes (never past the absolute expiry) when
/// the last extension is a minute old or more.
pub async fn authenticate(
    pool: &PgPool,
    token: &SessionToken,
    now: Timestamp,
) -> Result<Option<PortalPrincipal>, DbError> {
    let mut tx = SystemTx::begin(pool).await?;
    let Some(row) = sqlx::query(FIND)
        .bind(&token.hash()[..])
        .fetch_optional(tx.conn())
        .await?
    else {
        return Ok(None);
    };
    let session_id = PortalSessionId::from_uuid(row.try_get("id")?);
    let created_at = timestamp(&row, "created_at")?;
    let last_seen_at = timestamp(&row, "last_seen_at")?;
    let idle_expires_at = timestamp(&row, "idle_expires_at")?;
    let absolute_expires_at = timestamp(&row, "absolute_expires_at")?;
    let anonymized: bool = row.try_get("anonymized")?;
    if now >= idle_expires_at || now >= absolute_expires_at || anonymized {
        sqlx::query(DELETE)
            .bind(session_id.as_uuid())
            .execute(tx.conn())
            .await?;
        tx.commit().await?;
        return Ok(None);
    }
    if clock::until(last_seen_at, now) >= EXTEND_INTERVAL {
        let (idle, _) = expiries(created_at, now);
        sqlx::query(EXTEND)
            .bind(session_id.as_uuid())
            .bind(micros(now))
            .bind(micros(idle))
            .execute(tx.conn())
            .await?;
    }
    tx.commit().await?;
    Ok(Some(PortalPrincipal {
        scope: TenantScope::new(OrganizationId::from_uuid(row.try_get("organization_id")?)),
        session_id,
        business_unit_id: BusinessUnitId::from_uuid(row.try_get("business_unit_id")?),
        candidate_id: CandidateId::from_uuid(row.try_get("candidate_id")?),
        created_at,
        evidence_message_id: row.try_get("evidence_message_id")?,
    }))
}

/// Ends the principal's session. Returns whether it still existed.
pub async fn end(pool: &PgPool, principal: &PortalPrincipal) -> Result<bool, DbError> {
    let mut tx = TenantTx::begin(pool, principal.scope()).await?;
    let ended = repo::portal::delete_session(
        &mut tx,
        principal.business_unit_id,
        principal.candidate_id,
        principal.session_id,
    )
    .await?;
    tx.commit().await?;
    Ok(ended)
}

/// System scope: deletes every portal session whose idle (and therefore absolute) expiry has
/// passed at `now`.
pub async fn purge_expired(pool: &PgPool, now: Timestamp) -> Result<u64, DbError> {
    let mut tx = SystemTx::begin(pool).await?;
    let deleted = sqlx::query(PURGE)
        .bind(micros(now))
        .execute(tx.conn())
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn sessions_last_two_hours_and_idle_out_after_thirty_minutes() {
        let opened: Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
        let (idle, absolute) = expiries(opened, opened);
        assert_eq!(idle, clock::add(opened, Duration::from_secs(30 * 60)));
        assert_eq!(absolute, clock::add(opened, Duration::from_secs(2 * 3600)));
        let late = clock::add(opened, Duration::from_secs(2 * 3600 - 60));
        assert_eq!(expiries(opened, late).0, absolute);
    }
}
