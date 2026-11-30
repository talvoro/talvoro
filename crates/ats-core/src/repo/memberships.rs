//! `business_unit_memberships`, read through the caller's own tenant transaction. Changing
//! memberships arrives with the team API (spec §7.5).

use std::collections::BTreeMap;

use sqlx::Row;

use crate::auth::permissions::BusinessUnitRole;
use crate::db::DbError;
use crate::ids::{BusinessUnitId, UserId};
use crate::repo::tenant_sql;
use crate::tenancy::TenantTx;

const FOR_USER: &str = "\
SELECT business_unit_id, role
FROM business_unit_memberships
WHERE /*tenant*/organization_id = $1 AND user_id = $2";

const COUNT_ROLE_IN_UNIT: &str = "\
SELECT count(*)
FROM business_unit_memberships
WHERE /*tenant*/organization_id = $1 AND business_unit_id = $2 AND role = $3";

/// The queries that address one unit by its ID (see [`crate::repo::business_units::UNIT_QUERIES`]).
pub const UNIT_QUERIES: [&str; 1] = [COUNT_ROLE_IN_UNIT];

/// The memberships of one user of the transaction's organization, by unit. Empty for a user of
/// another organization.
pub async fn for_user(
    tx: &mut TenantTx,
    user_id: UserId,
) -> Result<BTreeMap<BusinessUnitId, BusinessUnitRole>, DbError> {
    let organization_id = tx.organization_id();
    let rows = sqlx::query(&tenant_sql(FOR_USER))
        .bind(organization_id.as_uuid())
        .bind(user_id.as_uuid())
        .fetch_all(tx.conn())
        .await?;
    rows.into_iter()
        .map(|row| {
            let role: String = row.try_get("role")?;
            Ok((
                BusinessUnitId::from_uuid(row.try_get("business_unit_id")?),
                BusinessUnitRole::parse(&role)
                    .ok_or_else(|| DbError::Query(Box::new(UnknownRole)))?,
            ))
        })
        .collect()
}

/// How many memberships with `role` one unit of the transaction's organization has.
pub async fn count_role_in_unit(
    tx: &mut TenantTx,
    business_unit_id: BusinessUnitId,
    role: BusinessUnitRole,
) -> Result<i64, DbError> {
    let organization_id = tx.organization_id();
    Ok(sqlx::query_scalar(&tenant_sql(COUNT_ROLE_IN_UNIT))
        .bind(organization_id.as_uuid())
        .bind(business_unit_id.as_uuid())
        .bind(role.as_str())
        .fetch_one(tx.conn())
        .await?)
}

#[derive(Debug, thiserror::Error)]
#[error("business_unit_memberships.role holds a value this build does not know")]
struct UnknownRole;
