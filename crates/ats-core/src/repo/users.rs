//! `users`, read and changed through the caller's own tenant transaction.

use std::fmt;

use jiff::Timestamp;
use sqlx::Row;

use crate::auth::{OrgRole, UserStatus};
use crate::db::DbError;
use crate::ids::UserId;
use crate::repo::{from_micros, micros, tenant_sql};
use crate::tenancy::TenantTx;

/// A user of the caller's organization. `Debug` never shows the email.
#[derive(Clone, PartialEq, Eq)]
pub struct User {
    pub id: UserId,
    /// Trimmed and lowercased. Personal data: never log it.
    pub email: String,
    pub display_name: String,
    pub org_role: OrgRole,
    pub status: UserStatus,
    pub last_sign_in_at: Option<Timestamp>,
}

impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("email", &"[REDACTED]")
            .field("display_name", &"[REDACTED]")
            .field("org_role", &self.org_role)
            .field("status", &self.status)
            .field("last_sign_in_at", &self.last_sign_in_at)
            .finish()
    }
}

const GET: &str = "\
SELECT id, email, display_name, org_role, status,
       (extract(epoch FROM last_sign_in_at) * 1000000)::bigint AS last_sign_in_at
FROM users
WHERE /*tenant*/organization_id = $1 AND id = $2";

const RECORD_SIGN_IN: &str = "\
UPDATE users
SET last_sign_in_at = to_timestamp($3::float8 / 1000000),
    password_hash = COALESCE($4, password_hash)
WHERE /*tenant*/organization_id = $1 AND id = $2";

/// One user of the transaction's organization, or `None` (also for a user of another
/// organization).
pub async fn get(tx: &mut TenantTx, id: UserId) -> Result<Option<User>, DbError> {
    let organization_id = tx.organization_id();
    let row = sqlx::query(&tenant_sql(GET))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let role: String = row.try_get("org_role")?;
    let status: String = row.try_get("status")?;
    let last_sign_in_at: Option<i64> = row.try_get("last_sign_in_at")?;
    Ok(Some(User {
        id: UserId::from_uuid(row.try_get("id")?),
        email: row.try_get("email")?,
        display_name: row.try_get("display_name")?,
        org_role: OrgRole::parse(&role).ok_or_else(|| unknown("org_role"))?,
        status: UserStatus::parse(&status).ok_or_else(|| unknown("status"))?,
        last_sign_in_at: last_sign_in_at.map(from_micros),
    }))
}

/// Records a successful sign-in at `at` and, when `new_password_hash` is set, replaces the
/// stored hash (a rehash with the current parameters). Returns whether the user was found.
pub async fn record_sign_in(
    tx: &mut TenantTx,
    id: UserId,
    at: Timestamp,
    new_password_hash: Option<&str>,
) -> Result<bool, DbError> {
    let organization_id = tx.organization_id();
    let result = sqlx::query(&tenant_sql(RECORD_SIGN_IN))
        .bind(organization_id.as_uuid())
        .bind(id.as_uuid())
        .bind(micros(at))
        .bind(new_password_hash)
        .execute(tx.conn())
        .await?;
    Ok(result.rows_affected() == 1)
}

/// A stored value outside its column's `CHECK` constraint: the schema and the code disagree.
#[derive(Debug, thiserror::Error)]
#[error("users.{0} holds a value this build does not know")]
pub(crate) struct UnknownValue(pub(crate) &'static str);

fn unknown(column: &'static str) -> DbError {
    DbError::Query(Box::new(UnknownValue(column)))
}
