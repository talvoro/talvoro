//! `invitations` and `invitation_memberships`, read and changed through the caller's own tenant
//! transaction. Looking an invitation up by its token happens before the tenant is known, in
//! system scope ([`crate::auth::invitations`]).
//!
//! An invitation is *pending* while it is neither accepted nor revoked; an expired pending
//! invitation can still be resent. Only the SHA-256 of its token is stored.

use std::collections::BTreeMap;

use jiff::Timestamp;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::auth::OrgRole;
use crate::auth::permissions::BusinessUnitRole;
use crate::db::DbError;
use crate::ids::{BusinessUnitId, InvitationId, UserId};
use crate::repo::{from_micros, micros, tenant_sql};
use crate::tenancy::TenantTx;

/// An invitation of the caller's organization. `Debug` never shows the email.
#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub id: InvitationId,
    /// Trimmed and lowercased. Personal data: never log it.
    pub email: String,
    pub org_role: OrgRole,
    /// The memberships the invited person gets on acceptance (`member` invitations only).
    pub memberships: BTreeMap<BusinessUnitId, BusinessUnitRole>,
    pub invited_by: UserId,
    pub created_at: Timestamp,
    pub sent_at: Timestamp,
    pub expires_at: Timestamp,
    pub accepted_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
}

impl Invitation {
    /// Neither accepted nor revoked (it may have expired).
    pub fn is_pending(&self) -> bool {
        self.accepted_at.is_none() && self.revoked_at.is_none()
    }
}

impl std::fmt::Debug for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invitation")
            .field("id", &self.id)
            .field("email", &"[REDACTED]")
            .field("org_role", &self.org_role)
            .field("memberships", &self.memberships)
            .field("invited_by", &self.invited_by)
            .field("created_at", &self.created_at)
            .field("sent_at", &self.sent_at)
            .field("expires_at", &self.expires_at)
            .field("accepted_at", &self.accepted_at)
            .field("revoked_at", &self.revoked_at)
            .finish()
    }
}

/// An invitation to store. `email` is already normalized; the units of `memberships` are already
/// known to belong to the transaction's organization.
pub struct NewInvitation<'a> {
    pub id: InvitationId,
    pub email: &'a str,
    pub org_role: OrgRole,
    pub memberships: &'a BTreeMap<BusinessUnitId, BusinessUnitRole>,
    pub invited_by: UserId,
    pub token_hash: [u8; 32],
    pub now: Timestamp,
    pub expires_at: Timestamp,
}

macro_rules! columns {
    () => {
        "id, email, org_role, invited_by,
       (extract(epoch FROM created_at) * 1000000)::bigint AS created_at,
       (extract(epoch FROM sent_at) * 1000000)::bigint AS sent_at,
       (extract(epoch FROM expires_at) * 1000000)::bigint AS expires_at,
       (extract(epoch FROM accepted_at) * 1000000)::bigint AS accepted_at,
       (extract(epoch FROM revoked_at) * 1000000)::bigint AS revoked_at"
    };
}

const GET: &str = concat!(
    "SELECT ",
    columns!(),
    "
FROM invitations
WHERE /*tenant*/organization_id = $1 AND id = $2"
);

const LIST_PENDING: &str = concat!(
    "SELECT ",
    columns!(),
    "
FROM invitations
WHERE /*tenant*/organization_id = $1 AND accepted_at IS NULL AND revoked_at IS NULL
ORDER BY sent_at DESC, id"
);

const MEMBERSHIPS: &str = "\
SELECT invitation_id, business_unit_id, role
FROM invitation_memberships
WHERE /*tenant*/organization_id = $1 AND invitation_id = ANY($2)";

const PENDING_FOR_EMAIL: &str = "\
SELECT id, org_role FROM invitations
WHERE /*tenant*/organization_id = $1 AND email = $2
  AND accepted_at IS NULL AND revoked_at IS NULL";

const INSERT: &str = "\
INSERT INTO invitations (
    id, organization_id, email, org_role, invited_by, token_hash, created_at, sent_at, expires_at
) VALUES (
    $2, $1, $3, $4, $5, $6, to_timestamp($7::float8 / 1000000),
    to_timestamp($7::float8 / 1000000), to_timestamp($8::float8 / 1000000)
)";

const INSERT_MEMBERSHIP: &str = "\
INSERT INTO invitation_memberships (organization_id, invitation_id, business_unit_id, role)
VALUES ($1, $2, $3, $4)";

const RESEND: &str = "\
UPDATE invitations
SET token_hash = $3, sent_at = to_timestamp($4::float8 / 1000000),
    expires_at = to_timestamp($5::float8 / 1000000)
WHERE /*tenant*/organization_id = $1 AND id = $2 AND accepted_at IS NULL AND revoked_at IS NULL";

const REVOKE: &str = "\
UPDATE invitations SET revoked_at = to_timestamp($3::float8 / 1000000)
WHERE /*tenant*/organization_id = $1 AND id = $2 AND accepted_at IS NULL AND revoked_at IS NULL";

const ACCEPT: &str = "\
UPDATE invitations SET accepted_at = to_timestamp($3::float8 / 1000000)
WHERE /*tenant*/organization_id = $1 AND id = $2 AND token_hash = $4
  AND accepted_at IS NULL AND revoked_at IS NULL
  AND expires_at > to_timestamp($3::float8 / 1000000)";

fn read(row: &PgRow) -> Result<Invitation, DbError> {
    let role: String = row.try_get("org_role")?;
    let optional = |column: &str| -> Result<Option<Timestamp>, DbError> {
        let value: Option<i64> = row.try_get(column)?;
        Ok(value.map(from_micros))
    };
    Ok(Invitation {
        id: InvitationId::from_uuid(row.try_get("id")?),
        email: row.try_get("email")?,
        org_role: OrgRole::parse(&role).ok_or_else(|| unknown("org_role"))?,
        memberships: BTreeMap::new(),
        invited_by: UserId::from_uuid(row.try_get("invited_by")?),
        created_at: from_micros(row.try_get("created_at")?),
        sent_at: from_micros(row.try_get("sent_at")?),
        expires_at: from_micros(row.try_get("expires_at")?),
        accepted_at: optional("accepted_at")?,
        revoked_at: optional("revoked_at")?,
    })
}

/// Fills in the memberships of `invitations`, all of the transaction's organization.
async fn with_memberships(
    tx: &mut TenantTx,
    mut invitations: Vec<Invitation>,
) -> Result<Vec<Invitation>, DbError> {
    if invitations.is_empty() {
        return Ok(invitations);
    }
    let organization_id = tx.organization_id();
    let ids: Vec<Uuid> = invitations.iter().map(|i| i.id.as_uuid()).collect();
    let rows = sqlx::query(&tenant_sql(MEMBERSHIPS))
        .bind(organization_id.as_uuid())
        .bind(&ids)
        .fetch_all(tx.conn())
        .await?;
    for row in rows {
        let id = InvitationId::from_uuid(row.try_get("invitation_id")?);
        let role: String = row.try_get("role")?;
        let role = BusinessUnitRole::parse(&role).ok_or_else(|| unknown("role"))?;
        let unit = BusinessUnitId::from_uuid(row.try_get("business_unit_id")?);
        if let Some(invitation) = invitations.iter_mut().find(|i| i.id == id) {
            invitation.memberships.insert(unit, role);
        }
    }
    Ok(invitations)
}

/// One invitation of the transaction's organization, in any state, or `None` (also for one of
/// another organization).
pub async fn get(tx: &mut TenantTx, id: InvitationId) -> Result<Option<Invitation>, DbError> {
    let organization_id = tx.organization_id();
    let row = sqlx::query(&tenant_sql(GET))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .fetch_optional(tx.conn())
        .await?;
    let Some(invitation) = row.as_ref().map(read).transpose()? else {
        return Ok(None);
    };
    Ok(with_memberships(tx, vec![invitation]).await?.pop())
}

/// The pending invitations of the transaction's organization, newest first.
pub async fn list_pending(tx: &mut TenantTx) -> Result<Vec<Invitation>, DbError> {
    let organization_id = tx.organization_id();
    let rows = sqlx::query(&tenant_sql(LIST_PENDING))
        .bind(organization_id.as_uuid())
        .fetch_all(tx.conn())
        .await?;
    let invitations = rows.iter().map(read).collect::<Result<Vec<_>, _>>()?;
    with_memberships(tx, invitations).await
}

/// The pending invitation to a normalized address, including an expired one. Callers that
/// want to replace it hold the organization lock across this lookup and the write.
pub async fn pending_for_email(
    tx: &mut TenantTx,
    email: &str,
) -> Result<Option<(InvitationId, OrgRole)>, DbError> {
    let row: Option<(Uuid, String)> = sqlx::query_as(&tenant_sql(PENDING_FOR_EMAIL))
        .bind(tx.organization_id().as_uuid())
        .bind(email)
        .fetch_optional(tx.conn())
        .await?;
    row.map(|(id, role)| {
        let role = OrgRole::parse(&role).ok_or_else(|| unknown("org_role"))?;
        Ok((InvitationId::from_uuid(id), role))
    })
    .transpose()
}

/// Stores a new invitation. For a replacement, the caller first revokes the authorized
/// pending invitation in the same transaction.
pub async fn create(tx: &mut TenantTx, new: &NewInvitation<'_>) -> Result<Invitation, DbError> {
    let organization_id = tx.organization_id();
    sqlx::query(INSERT)
        .bind(organization_id.as_uuid())
        .bind(new.id.as_uuid())
        .bind(new.email)
        .bind(new.org_role.as_str())
        .bind(new.invited_by.as_uuid())
        .bind(&new.token_hash[..])
        .bind(micros(new.now))
        .bind(micros(new.expires_at))
        .execute(tx.conn())
        .await?;
    for (unit, role) in new.memberships {
        sqlx::query(INSERT_MEMBERSHIP)
            .bind(organization_id.as_uuid())
            .bind(new.id.as_uuid())
            .bind(unit.as_uuid())
            .bind(role.as_str())
            .execute(tx.conn())
            .await?;
    }
    get(tx, new.id).await?.ok_or_else(|| unknown("id"))
}

/// Gives a pending invitation a new token, sent at `now` and valid until `expires_at`; the
/// previous token stops working. Returns the invitation after the change, or `None` when the
/// organization has no such pending invitation.
pub async fn resend(
    tx: &mut TenantTx,
    id: InvitationId,
    token_hash: [u8; 32],
    now: Timestamp,
    expires_at: Timestamp,
) -> Result<Option<Invitation>, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(RESEND))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .bind(&token_hash[..])
        .bind(micros(now))
        .bind(micros(expires_at))
        .execute(tx.conn())
        .await?;
    if result.rows_affected() == 0 {
        return Ok(None);
    }
    get(tx, id).await
}

/// Revokes a pending invitation at `now`. Returns whether it was pending.
pub async fn revoke(tx: &mut TenantTx, id: InvitationId, now: Timestamp) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(REVOKE))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .bind(micros(now))
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Marks a pending, unexpired invitation whose current token has `token_hash` accepted at
/// `now`. Returns whether it was; `false` when another request accepted, revoked, or resent it
/// first, or it expired.
pub async fn mark_accepted(
    tx: &mut TenantTx,
    id: InvitationId,
    token_hash: [u8; 32],
    now: Timestamp,
) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(ACCEPT))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .bind(micros(now))
        .bind(&token_hash[..])
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}

#[derive(Debug, thiserror::Error)]
#[error("invitations.{0} holds a value this build does not know")]
struct UnknownValue(&'static str);

fn unknown(column: &'static str) -> DbError {
    DbError::Query(Box::new(UnknownValue(column)))
}
