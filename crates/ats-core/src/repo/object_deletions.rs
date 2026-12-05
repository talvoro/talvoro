//! `object_deletions`, the erasure outbox (consent and privacy spec §5.7.1, ADR 0004 §7): one row
//! per stored object an erasure must delete, written in the erasure's transaction and deleted
//! once the object is gone. Object keys hold no personal data.

use jiff::Timestamp;
use uuid::Uuid;

use crate::db::DbError;
use crate::repo::{micros, record_query, tenant_sql};
use crate::storage::ObjectKey;
use crate::tenancy::TenantTx;

/// One object an erasure still has to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDeletion {
    pub id: Uuid,
    pub object_key: ObjectKey,
}

/// Queues `key` for deletion under the erasure request `request_id`. Queuing the same key twice
/// for one request keeps one row.
pub(crate) async fn insert(
    tx: &mut TenantTx,
    request_id: Uuid,
    key: &ObjectKey,
    now: Timestamp,
) -> Result<(), DbError> {
    const INSERT: &str = "INSERT INTO object_deletions
    (id, organization_id, erasure_request_id, object_key, created_at)
VALUES ($2, $1, $3, $4, to_timestamp($5::float8 / 1000000))
ON CONFLICT (organization_id, erasure_request_id, object_key) DO NOTHING";
    record_query(INSERT);
    sqlx::query(INSERT)
        .bind(tx.organization_id().as_uuid())
        .bind(Uuid::new_v4())
        .bind(request_id)
        .bind(key.as_str())
        .bind(micros(now))
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Every object the erasure request `request_id` still has to delete, oldest first.
pub async fn pending(tx: &mut TenantTx, request_id: Uuid) -> Result<Vec<PendingDeletion>, DbError> {
    const PENDING: &str = "SELECT id, object_key FROM object_deletions
WHERE /*tenant*/organization_id = $1 AND erasure_request_id = $2
ORDER BY created_at, id";
    let rows: Vec<(Uuid, String)> = sqlx::query_as(&tenant_sql(PENDING))
        .bind(tx.organization_id().as_uuid())
        .bind(request_id)
        .fetch_all(tx.conn())
        .await?;
    rows.into_iter()
        .map(|(id, key)| {
            let object_key = ObjectKey::parse(&key).map_err(|_| {
                DbError::Query("object_deletions holds an invalid object key".into())
            })?;
            Ok(PendingDeletion { id, object_key })
        })
        .collect()
}

/// Removes one row once its object is gone.
pub(crate) async fn delete(tx: &mut TenantTx, id: Uuid) -> Result<(), DbError> {
    const DELETE: &str =
        "DELETE FROM object_deletions WHERE /*tenant*/organization_id = $1 AND id = $2";
    sqlx::query(&tenant_sql(DELETE))
        .bind(tx.organization_id().as_uuid())
        .bind(id)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// The erasure requests that still have a row created at or before `before`.
pub(crate) async fn stale_requests(
    tx: &mut TenantTx,
    before: Timestamp,
) -> Result<Vec<Uuid>, DbError> {
    const STALE: &str = "SELECT DISTINCT erasure_request_id FROM object_deletions
WHERE /*tenant*/organization_id = $1 AND created_at <= to_timestamp($2::float8 / 1000000)
ORDER BY erasure_request_id";
    Ok(sqlx::query_scalar(&tenant_sql(STALE))
        .bind(tx.organization_id().as_uuid())
        .bind(micros(before))
        .fetch_all(tx.conn())
        .await?)
}
