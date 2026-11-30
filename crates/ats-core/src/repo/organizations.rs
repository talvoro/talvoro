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
