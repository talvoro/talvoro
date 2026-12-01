//! `sessions`, changed through the caller's own tenant transaction. Looking a session up by its
//! token happens before the tenant is known, in system scope ([`crate::auth::sessions`]).

use jiff::Timestamp;

use crate::db::DbError;
use crate::ids::{SessionId, UserId};
use crate::repo::{micros, tenant_sql};
use crate::tenancy::TenantTx;

/// A session to store. Only the SHA-256 of its token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewSession {
    pub id: SessionId,
    pub user_id: UserId,
    pub token_hash: [u8; 32],
    pub created_at: Timestamp,
    pub idle_expires_at: Timestamp,
    pub absolute_expires_at: Timestamp,
}

const INSERT: &str = "\
INSERT INTO sessions (
    id, organization_id, user_id, token_hash, created_at, last_seen_at, idle_expires_at,
    absolute_expires_at
) VALUES (
    $2, $1, $3, $4, to_timestamp($5::float8 / 1000000), to_timestamp($5::float8 / 1000000),
    to_timestamp($6::float8 / 1000000), to_timestamp($7::float8 / 1000000)
)";

const DELETE: &str = "DELETE FROM sessions WHERE /*tenant*/organization_id = $1 AND id = $2";

const DELETE_FOR_USER: &str = "\
DELETE FROM sessions
WHERE /*tenant*/organization_id = $1 AND user_id = $2 AND ($3::uuid IS NULL OR id <> $3)";

/// Stores a new session of a user of the transaction's organization.
pub async fn create(tx: &mut TenantTx, session: &NewSession) -> Result<(), DbError> {
    let organization_id = tx.organization_id();
    sqlx::query(INSERT)
        .bind(organization_id.as_uuid())
        .bind(session.id.as_uuid())
        .bind(session.user_id.as_uuid())
        .bind(&session.token_hash[..])
        .bind(micros(session.created_at))
        .bind(micros(session.idle_expires_at))
        .bind(micros(session.absolute_expires_at))
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Deletes one session of the transaction's organization. Returns whether it existed.
pub async fn delete(tx: &mut TenantTx, id: SessionId) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(DELETE))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Deletes every session of one user of the transaction's organization, except `keep` when it
/// is set. Returns how many ended.
pub async fn delete_for_user(
    tx: &mut TenantTx,
    user_id: UserId,
    keep: Option<SessionId>,
) -> Result<u64, DbError> {
    let organization_id = tx.organization_id();
    Ok(sqlx::query(&tenant_sql(DELETE_FOR_USER))
        .bind(organization_id.as_uuid())
        .bind(user_id.as_uuid())
        .bind(keep.map(SessionId::as_uuid))
        .execute(tx.conn())
        .await?
        .rows_affected())
}
