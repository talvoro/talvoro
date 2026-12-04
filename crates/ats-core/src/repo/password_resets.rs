//! `password_reset_tokens`, changed through the user's own tenant transaction. Looking a token up
//! by its hash happens before the tenant is known, in system scope
//! ([`crate::auth::password_reset`]). Only the SHA-256 of a token is stored.

use jiff::Timestamp;
use uuid::Uuid;

use crate::db::DbError;
use crate::ids::UserId;
use crate::repo::{micros, tenant_sql};
use crate::tenancy::TenantTx;

const DELETE_UNUSED_FOR_USER: &str = "\
DELETE FROM password_reset_tokens
WHERE /*tenant*/organization_id = $1 AND user_id = $2 AND used_at IS NULL";

const INSERT: &str = "\
INSERT INTO password_reset_tokens (id, organization_id, user_id, token_hash, created_at, expires_at)
VALUES ($2, $1, $3, $4, to_timestamp($5::float8 / 1000000), to_timestamp($6::float8 / 1000000))";

const CONSUME: &str = "\
UPDATE password_reset_tokens SET used_at = to_timestamp($4::float8 / 1000000)
WHERE /*tenant*/organization_id = $1 AND id = $2 AND token_hash = $3 AND used_at IS NULL
  AND expires_at > to_timestamp($4::float8 / 1000000)";

/// Stores a new reset token for one user of the transaction's organization, valid until
/// `expires_at`, and deletes the user's unused ones: only the newest link works. Returns the
/// issuance ID, which can identify delivery independently of the link's token.
pub async fn replace(
    tx: &mut TenantTx,
    user_id: UserId,
    token_hash: [u8; 32],
    now: Timestamp,
    expires_at: Timestamp,
) -> Result<Uuid, DbError> {
    // Serialize replacement even when there are no earlier tokens to lock.
    crate::repo::organizations::lock(tx).await?;
    let organization_id = tx.organization_id();
    let id = Uuid::new_v4();
    sqlx::query(&tenant_sql(DELETE_UNUSED_FOR_USER))
        .bind(organization_id.as_uuid())
        .bind(user_id.as_uuid())
        .execute(tx.conn())
        .await?;
    sqlx::query(INSERT)
        .bind(organization_id.as_uuid())
        .bind(id)
        .bind(user_id.as_uuid())
        .bind(&token_hash[..])
        .bind(micros(now))
        .bind(micros(expires_at))
        .execute(tx.conn())
        .await?;
    Ok(id)
}

/// Marks an unused, unexpired token of the transaction's organization used at `now`. Returns
/// whether it was; `false` when another request used it first, or it expired or was replaced.
pub async fn consume(
    tx: &mut TenantTx,
    id: Uuid,
    token_hash: [u8; 32],
    now: Timestamp,
) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(CONSUME))
        .bind(organization_id.as_uuid())
        .bind(id)
        .bind(&token_hash[..])
        .bind(micros(now))
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}
