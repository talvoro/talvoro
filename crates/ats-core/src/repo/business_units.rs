//! `business_units`, read through the caller's own tenant transaction.

use sqlx::Row;

use crate::country_packs::DistanceUnit;
use crate::db::DbError;
use crate::ids::BusinessUnitId;
use crate::repo::tenant_sql;
use crate::tenancy::TenantTx;

/// A business unit of the caller's organization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusinessUnit {
    pub id: BusinessUnitId,
    pub name: String,
    pub country_code: String,
    pub currency_code: String,
    pub distance_unit: DistanceUnit,
    pub is_external_client: bool,
    pub archived: bool,
}

const LIST: &str = "\
SELECT id, name, country_code, currency_code, distance_unit, is_external_client,
       archived_at IS NOT NULL AS archived
FROM business_units
WHERE /*tenant*/organization_id = $1 AND ($2 OR archived_at IS NULL)
ORDER BY lower(name), id";

/// The business units of the transaction's organization, by name. Archived units only when
/// `include_archived`.
pub async fn list(tx: &mut TenantTx, include_archived: bool) -> Result<Vec<BusinessUnit>, DbError> {
    let organization_id = tx.organization_id();
    let rows = sqlx::query(&tenant_sql(LIST))
        .bind(organization_id.as_uuid())
        .bind(include_archived)
        .fetch_all(tx.conn())
        .await?;
    rows.into_iter()
        .map(|row| {
            let unit: String = row.try_get("distance_unit")?;
            Ok(BusinessUnit {
                id: BusinessUnitId::from_uuid(row.try_get("id")?),
                name: row.try_get("name")?,
                country_code: row.try_get("country_code")?,
                currency_code: row.try_get("currency_code")?,
                distance_unit: DistanceUnit::parse(&unit)
                    .ok_or_else(|| DbError::Query(Box::new(UnknownDistanceUnit)))?,
                is_external_client: row.try_get("is_external_client")?,
                archived: row.try_get("archived")?,
            })
        })
        .collect::<Result<_, DbError>>()
}

#[derive(Debug, thiserror::Error)]
#[error("business_units.distance_unit holds a value this build does not know")]
struct UnknownDistanceUnit;
