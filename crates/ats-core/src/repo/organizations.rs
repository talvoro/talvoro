//! `organizations`, read through the caller's own tenant transaction.

use jiff::Timestamp;
use sqlx::Row;

use crate::db::DbError;
use crate::ids::OrganizationId;
use crate::repo::{from_micros, tenant_sql};
use crate::tenancy::TenantTx;

/// The caller's organization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organization {
    pub id: OrganizationId,
    pub slug: String,
    pub name: String,
    pub created_at: Timestamp,
}

const GET: &str = "\
SELECT id, slug, name, (extract(epoch FROM created_at) * 1000000)::bigint AS created_at
FROM organizations
WHERE /*tenant*/id = $1
ORDER BY id";

/// The transaction's organization.
pub async fn current(tx: &mut TenantTx) -> Result<Option<Organization>, DbError> {
    let organization_id = tx.organization_id();
    let row = sqlx::query(&tenant_sql(GET))
        .bind(organization_id.as_uuid())
        .fetch_optional(tx.conn())
        .await?;
    row.map(|row| {
        Ok(Organization {
            id: OrganizationId::from_uuid(row.try_get("id")?),
            slug: row.try_get("slug")?,
            name: row.try_get("name")?,
            created_at: from_micros(row.try_get("created_at")?),
        })
    })
    .transpose()
    .map_err(|err: sqlx::Error| err.into())
}

const RENAME: &str = "\
UPDATE organizations SET name = $2
WHERE /*tenant*/id = $1";

const LOCK: &str = "\
SELECT id FROM organizations
WHERE /*tenant*/id = $1
FOR NO KEY UPDATE";

/// Renames the transaction's organization. `name` is already validated. Returns whether it
/// changed.
pub async fn rename(tx: &mut TenantTx, name: &str) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(RENAME))
        .bind(organization_id.as_uuid())
        .bind(name)
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Locks the transaction's organization row until the transaction ends, so that checks of an
/// organization-wide invariant (at least one active business unit, no `client_reviewer` in a
/// unit that stops being an external client) cannot race with each other. Foreign-key checks
/// can still take key-share locks while an organization writer waits on a candidate.
pub async fn lock(tx: &mut TenantTx) -> Result<(), DbError> {
    let organization_id = tx.organization_id();
    sqlx::query(&tenant_sql(LOCK))
        .bind(organization_id.as_uuid())
        .fetch_optional(tx.conn())
        .await?;
    Ok(())
}
