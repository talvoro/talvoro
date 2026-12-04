//! Candidate data changes made by the privacy registry.

use jiff::Timestamp;

use crate::db::DbError;
use crate::ids::{BusinessUnitId, CandidateId};
use crate::repo::{micros, tenant_sql};
use crate::tenancy::TenantTx;

/// Clears the identifying fields, keeping the candidate for funnel counts. The caller holds the
/// candidate lock and has checked whether erasure already took place.
pub(crate) async fn anonymize(
    tx: &mut TenantTx,
    unit: BusinessUnitId,
    candidate: CandidateId,
    now: Timestamp,
) -> Result<(), DbError> {
    const ANONYMIZE: &str = "UPDATE candidates
SET full_name = NULL, email = NULL, phone = NULL, country_code = NULL, locale = DEFAULT,
    anonymized_at = to_timestamp($4::float8 / 1000000)
WHERE /*tenant*/organization_id = $1 AND business_unit_id = $2 AND id = $3 AND anonymized_at IS NULL";
    sqlx::query(&tenant_sql(ANONYMIZE))
        .bind(tx.organization_id().as_uuid())
        .bind(unit.as_uuid())
        .bind(candidate.as_uuid())
        .bind(micros(now))
        .execute(tx.conn())
        .await?;
    Ok(())
}
