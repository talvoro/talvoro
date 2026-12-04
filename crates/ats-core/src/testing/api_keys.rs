//! API key fixtures (spec §5.5): keys stored directly, without the API.

use jiff::Timestamp;
use sqlx::PgPool;

use crate::auth::api_keys::ApiKeyToken;
use crate::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use crate::ids::{ApiKeyId, BusinessUnitId, OrganizationId, UserId};
use crate::repo;
use crate::repo::api_keys::NewApiKey;
use crate::tenancy::{TenantScope, TenantTx};

/// A stored key and the full key to present as `Authorization: Bearer`.
#[derive(Debug, Clone)]
pub struct StoredKey {
    pub id: ApiKeyId,
    pub token: ApiKeyToken,
}

impl StoredKey {
    /// The value of the `Authorization` header.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.token.expose())
    }
}

/// Stores a key of `organization_id` with `grant`, created by `created_by` at `now`, named
/// `name`, expiring at `expires_at`. The grant's unit must belong to the organization.
pub async fn insert_api_key(
    pool: &PgPool,
    organization_id: OrganizationId,
    created_by: UserId,
    name: &str,
    grant: ApiKeyGrant,
    now: Timestamp,
    expires_at: Option<Timestamp>,
) -> StoredKey {
    let token = ApiKeyToken::generate();
    let id = ApiKeyId::new();
    let mut tx = TenantTx::begin(pool, &TenantScope::new(organization_id))
        .await
        .expect("begin");
    repo::api_keys::create(
        &mut tx,
        &NewApiKey {
            id,
            token: &token,
            name,
            grant,
            created_by,
            now,
            expires_at,
        },
    )
    .await
    .expect("insert API key");
    tx.commit().await.expect("commit");
    StoredKey { id, token }
}

/// Every `api_keys` row of the transaction's organization: its key ID, its stored secret hash,
/// and the whole row as JSON text, to prove what is (and is not) stored.
pub async fn stored_columns(tx: &mut TenantTx) -> Vec<(String, Vec<u8>, String)> {
    sqlx::query_as(
        "SELECT key_id, secret_hash, row_to_json(api_keys)::text FROM api_keys
         WHERE organization_id = $1",
    )
    .bind(tx.organization_id().as_uuid())
    .fetch_all(tx.conn())
    .await
    .expect("read api_keys")
}

/// Stores a unit-scoped admin and an unscoped recruiter in an isolated test database. This
/// deliberately removes the database pairing constraint to exercise the authenticator's
/// independent checks on rows left by an incompatible schema.
pub async fn keys_with_inconsistent_grants(
    pool: &PgPool,
    organization_id: OrganizationId,
    owner: UserId,
    unit: BusinessUnitId,
    now: Timestamp,
) -> [StoredKey; 2] {
    let admin = insert_api_key(
        pool,
        organization_id,
        owner,
        "Inconsistent admin",
        ApiKeyGrant::OrganizationAdmin,
        now,
        None,
    )
    .await;
    let recruiter = insert_api_key(
        pool,
        organization_id,
        owner,
        "Inconsistent recruiter",
        ApiKeyGrant::BusinessUnit {
            business_unit_id: unit,
            role: BusinessUnitRole::Recruiter,
        },
        now,
        None,
    )
    .await;
    let mut tx = TenantTx::begin(pool, &TenantScope::new(organization_id))
        .await
        .expect("begin");
    sqlx::query("ALTER TABLE api_keys DROP CONSTRAINT api_keys_check")
        .execute(tx.conn())
        .await
        .expect("allow inconsistent grants in this test database");
    let result = sqlx::query(
        "UPDATE api_keys SET business_unit_id = CASE WHEN id = $2 THEN $4 ELSE NULL END
         WHERE organization_id = $1 AND id IN ($2, $3)",
    )
    .bind(organization_id.as_uuid())
    .bind(admin.id.as_uuid())
    .bind(recruiter.id.as_uuid())
    .bind(unit.as_uuid())
    .execute(tx.conn())
    .await
    .expect("store inconsistent grants");
    assert_eq!(result.rows_affected(), 2);
    tx.commit().await.expect("commit");
    [admin, recruiter]
}
