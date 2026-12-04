//! `portal_links` and `portal_sessions`, changed through a tenant transaction. Looking a link or
//! a session up by its token hash happens before the tenant is known, in the system-scope
//! functions of [`crate::portal`]. Only the SHA-256 of a token is stored.
//!
//! Every query filters on the transaction's organization, the candidate's business unit, and
//! the candidate (REL-01, ADR 0004 §6).

use jiff::Timestamp;

use crate::db::DbError;
use crate::ids::{BusinessUnitId, CandidateId, PortalLinkId, PortalSessionId};
use crate::repo::{micros, record_query, tenant_sql};
use crate::tenancy::TenantTx;

const INSERT_LINK: &str = "\
INSERT INTO portal_links (
    id, organization_id, business_unit_id, candidate_id, token_sha256, message_id, created_at,
    expires_at
) VALUES ($4, $1, $2, $3, $5, $6, to_timestamp($7::float8 / 1000000),
    to_timestamp($8::float8 / 1000000))";

const DELETE_SESSION: &str = "\
DELETE FROM portal_sessions
WHERE /*tenant*/organization_id = $1 AND business_unit_id = $2 AND candidate_id = $3 AND id = $4";

/// The queries of this module, for the REL-01 test.
pub const UNIT_QUERIES: [&str; 2] = [INSERT_LINK, DELETE_SESSION];

/// A magic link to store: only the token's hash and the Message-ID of the email that carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLink {
    pub id: PortalLinkId,
    pub token_sha256: [u8; 32],
    pub message_id: String,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

/// Stores a magic link for one candidate of `unit` in the transaction's organization.
pub async fn insert_link(
    tx: &mut TenantTx,
    unit: BusinessUnitId,
    candidate: CandidateId,
    link: &NewLink,
) -> Result<(), DbError> {
    let organization_id = tx.organization_id();
    record_query(INSERT_LINK);
    sqlx::query(INSERT_LINK)
        .bind(organization_id.as_uuid())
        .bind(unit.as_uuid())
        .bind(candidate.as_uuid())
        .bind(link.id.as_uuid())
        .bind(&link.token_sha256[..])
        .bind(&link.message_id)
        .bind(micros(link.created_at))
        .bind(micros(link.expires_at))
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// Deletes one session of one candidate of `unit`. Returns whether it existed.
pub async fn delete_session(
    tx: &mut TenantTx,
    unit: BusinessUnitId,
    candidate: CandidateId,
    session: PortalSessionId,
) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let deleted = sqlx::query(&tenant_sql(DELETE_SESSION))
        .bind(organization_id.as_uuid())
        .bind(unit.as_uuid())
        .bind(candidate.as_uuid())
        .bind(session.as_uuid())
        .execute(tx.conn())
        .await?
        .rows_affected();
    Ok(deleted == 1)
}

/// Ends all portal sessions and removes the sign-in links of an erased candidate.
pub(crate) async fn erase_sign_in(
    tx: &mut TenantTx,
    unit: BusinessUnitId,
    candidate: CandidateId,
) -> Result<(), DbError> {
    const LINKS: &str = "DELETE FROM portal_links
        WHERE /*tenant*/organization_id = $1 AND business_unit_id = $2 AND candidate_id = $3";
    const SESSIONS: &str = "DELETE FROM portal_sessions
        WHERE /*tenant*/organization_id = $1 AND business_unit_id = $2 AND candidate_id = $3";
    let organization = tx.organization_id().as_uuid();
    for query in [LINKS, SESSIONS] {
        sqlx::query(&tenant_sql(query))
            .bind(organization)
            .bind(unit.as_uuid())
            .bind(candidate.as_uuid())
            .execute(tx.conn())
            .await?;
    }
    Ok(())
}
