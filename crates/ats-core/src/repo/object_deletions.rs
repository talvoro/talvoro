//! `object_deletions`, the scheduled object deletions (offers and onboarding spec §7.17, which
//! amends the consent and privacy spec §5.7.1 and ADR 0004 §7): one row per deletion intent, the
//! stored object to delete, why, and when it is due. A writer inserts its rows in the transaction
//! of their cause and enqueues nothing; a row is deleted once its object is gone. An erasure's
//! rows also name its request. Object keys hold no personal data.
//!
//! "Due" is read on the database clock ([`DueClock::Database`]), so writers and workers on
//! different hosts agree on it; tests inject a clock instead.

use std::sync::Arc;

use jiff::Timestamp;
use uuid::Uuid;

use crate::ai::Clock;
use crate::db::DbError;
use crate::repo::{micros, record_query, tenant_sql};
use crate::storage::ObjectKey;
use crate::tenancy::TenantTx;

/// Why an object is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeletionReason {
    /// A candidate's erasure (consent and privacy spec §7.6).
    Erasure,
    /// A newer object replaced it.
    Superseded,
    /// Staff disposed of it.
    Disposed,
    /// An upload failed its checks at confirmation.
    UploadRejected,
    /// The reconcile of an unfinished upload.
    UploadReconcile,
}

impl DeletionReason {
    pub const ALL: [Self; 5] = [
        Self::Erasure,
        Self::Superseded,
        Self::Disposed,
        Self::UploadRejected,
        Self::UploadReconcile,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Erasure => "erasure",
            Self::Superseded => "superseded",
            Self::Disposed => "disposed",
            Self::UploadRejected => "upload_rejected",
            Self::UploadReconcile => "upload_reconcile",
        }
    }
}

/// When a deletion intent is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// At once on every clock: the earlier of the intent's own time and the database clock.
    AtOnce,
    /// At this instant.
    At(Timestamp),
}

/// The clock that decides which rows are due.
#[derive(Clone, Default)]
pub enum DueClock {
    /// The database's `now()`. What the workers use outside tests.
    #[default]
    Database,
    /// An injected clock, for tests.
    Injected(Arc<dyn Clock>),
}

impl std::fmt::Debug for DueClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database => f.write_str("Database"),
            Self::Injected(_) => f.write_str("Injected"),
        }
    }
}

impl DueClock {
    /// The bound parameter of a due check: `NULL` means the database clock.
    pub(crate) fn bind(&self) -> Option<i64> {
        match self {
            Self::Database => None,
            Self::Injected(clock) => Some(micros(clock.now())),
        }
    }
}

/// One deletion intent, as a writer queues it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDeletion<'a> {
    pub object_key: &'a ObjectKey,
    pub reason: DeletionReason,
    /// The erasure request that queued it, if any.
    pub erasure_request_id: Option<Uuid>,
    pub due: Due,
}

/// One due object still to delete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDeletion {
    pub id: Uuid,
    pub object_key: ObjectKey,
}

/// Why a deletion intent was refused.
#[derive(Debug, thiserror::Error)]
pub enum ScheduleError {
    /// The key lies outside the transaction's organization.
    #[error("an object deletion names another organization's object")]
    ForeignKey,
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<ScheduleError> for DbError {
    fn from(error: ScheduleError) -> Self {
        match error {
            ScheduleError::Db(error) => error,
            ScheduleError::ForeignKey => DbError::Query(error.to_string().into()),
        }
    }
}

/// Queues `deletion` in `tx`, written at `now`. Queuing an intent of the same key and due time
/// again keeps one row. A key outside the transaction's organization is refused.
pub async fn schedule(
    tx: &mut TenantTx,
    deletion: &NewDeletion<'_>,
    now: Timestamp,
) -> Result<(), ScheduleError> {
    const INSERT: &str = "INSERT INTO object_deletions
    (id, organization_id, erasure_request_id, object_key, reason, created_at, due_at)
VALUES ($2, $1, $3, $4, $5, to_timestamp($6::float8 / 1000000),
    CASE WHEN $7::float8 IS NULL THEN LEAST(to_timestamp($6::float8 / 1000000), now())
         ELSE to_timestamp($7::float8 / 1000000) END)
ON CONFLICT (organization_id, object_key, due_at) DO NOTHING";
    let organization = tx.organization_id().as_uuid();
    if !deletion.object_key.belongs_to(organization) {
        return Err(ScheduleError::ForeignKey);
    }
    let due_at = match deletion.due {
        Due::AtOnce => None,
        Due::At(at) => Some(micros(at)),
    };
    record_query(INSERT);
    sqlx::query(INSERT)
        .bind(organization)
        .bind(Uuid::new_v4())
        .bind(deletion.erasure_request_id)
        .bind(deletion.object_key.as_str())
        .bind(deletion.reason.as_str())
        .bind(micros(now))
        .bind(due_at)
        .execute(tx.conn())
        .await
        .map_err(DbError::from)?;
    Ok(())
}

/// Queues `key` for deletion at once under the erasure request `request_id`.
pub(crate) async fn insert(
    tx: &mut TenantTx,
    request_id: Uuid,
    key: &ObjectKey,
    now: Timestamp,
) -> Result<(), DbError> {
    let deletion = NewDeletion {
        object_key: key,
        reason: DeletionReason::Erasure,
        erasure_request_id: Some(request_id),
        due: Due::AtOnce,
    };
    Ok(schedule(tx, &deletion, now).await?)
}

fn pending_rows(rows: Vec<(Uuid, String)>) -> Result<Vec<PendingDeletion>, DbError> {
    rows.into_iter()
        .map(|(id, key)| {
            let object_key = ObjectKey::parse(&key).map_err(|_| {
                DbError::Query("object_deletions holds an invalid object key".into())
            })?;
            Ok(PendingDeletion { id, object_key })
        })
        .collect()
}

/// Every object the erasure request `request_id` still has to delete and that is due on the
/// database clock, oldest first.
pub async fn pending(tx: &mut TenantTx, request_id: Uuid) -> Result<Vec<PendingDeletion>, DbError> {
    const PENDING: &str = "SELECT id, object_key FROM object_deletions
WHERE /*tenant*/organization_id = $1 AND erasure_request_id = $2 AND due_at <= now()
ORDER BY due_at, created_at, id";
    let rows: Vec<(Uuid, String)> = sqlx::query_as(&tenant_sql(PENDING))
        .bind(tx.organization_id().as_uuid())
        .bind(request_id)
        .fetch_all(tx.conn())
        .await?;
    pending_rows(rows)
}

/// At most `limit` of the organization's rows that are due on `clock`, oldest first.
pub async fn due(
    tx: &mut TenantTx,
    clock: &DueClock,
    limit: i64,
) -> Result<Vec<PendingDeletion>, DbError> {
    const DUE: &str = "SELECT id, object_key FROM object_deletions
WHERE /*tenant*/organization_id = $1
  AND due_at <= COALESCE(to_timestamp($2::float8 / 1000000), now())
ORDER BY due_at, created_at, id
LIMIT $3";
    let rows: Vec<(Uuid, String)> = sqlx::query_as(&tenant_sql(DUE))
        .bind(tx.organization_id().as_uuid())
        .bind(clock.bind())
        .bind(limit)
        .fetch_all(tx.conn())
        .await?;
    pending_rows(rows)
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

/// The erasure requests that still have a row written and due at or before `before`. An erasure's
/// own rows are due when written, so this is their age, as before scheduled deletions existed.
pub(crate) async fn stale_requests(
    tx: &mut TenantTx,
    before: Timestamp,
) -> Result<Vec<Uuid>, DbError> {
    const STALE: &str = "SELECT DISTINCT erasure_request_id FROM object_deletions
WHERE /*tenant*/organization_id = $1 AND erasure_request_id IS NOT NULL
  AND GREATEST(created_at, due_at) <= to_timestamp($2::float8 / 1000000)
ORDER BY erasure_request_id";
    Ok(sqlx::query_scalar(&tenant_sql(STALE))
        .bind(tx.organization_id().as_uuid())
        .bind(micros(before))
        .fetch_all(tx.conn())
        .await?)
}
