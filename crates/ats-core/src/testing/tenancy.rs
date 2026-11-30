//! Tenant test fixtures. S1 has no API that creates users or changes their status, so tests use
//! these system-scope helpers; they exist only in the `test-support` build.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use sqlx::PgPool;

use crate::auth::password::{HashingFailed, PasswordHasher, Verification};
use crate::auth::{OrgRole, UserStatus};
use crate::ids::{BusinessUnitId, OrganizationId, UserId};
use crate::tenancy::SystemTx;

static EXPLICIT_TENANT_FILTER_REMOVED: AtomicBool = AtomicBool::new(false);

/// Removes the explicit `organization_id` filter from every repository query in this process,
/// so that only row-level security separates tenants. Use it in a test binary of its own: it
/// affects every test in the process and cannot be undone.
pub fn remove_explicit_tenant_filter() {
    EXPLICIT_TENANT_FILTER_REMOVED.store(true, Ordering::SeqCst);
}

/// Whether [`remove_explicit_tenant_filter`] was called in this process.
pub fn explicit_tenant_filter_removed() -> bool {
    EXPLICIT_TENANT_FILTER_REMOVED.load(Ordering::SeqCst)
}

/// Creates an organization with `slug` and one business unit (`US`). Returns both IDs.
pub async fn create_organization(pool: &PgPool, slug: &str) -> (OrganizationId, BusinessUnitId) {
    let organization_id = OrganizationId::new();
    let business_unit_id = BusinessUnitId::new();
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    sqlx::query(
        "INSERT INTO organizations (id, slug, name, created_at) VALUES ($1, $2, $2, now())",
    )
    .bind(organization_id.as_uuid())
    .bind(slug)
    .execute(tx.conn())
    .await
    .expect("insert organization");
    sqlx::query(
        "INSERT INTO business_units (id, organization_id, name, country_code, currency_code,
             distance_unit, created_at)
         VALUES ($1, $2, $3, 'US', 'USD', 'mi', now())",
    )
    .bind(business_unit_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(format!("{slug} unit"))
    .execute(tx.conn())
    .await
    .expect("insert business unit");
    tx.commit().await.expect("commit");
    (organization_id, business_unit_id)
}

/// Adds a business unit (`DE`) named `name` to an organization.
pub async fn create_business_unit(
    pool: &PgPool,
    organization_id: OrganizationId,
    name: &str,
) -> BusinessUnitId {
    let business_unit_id = BusinessUnitId::new();
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    sqlx::query(
        "INSERT INTO business_units (id, organization_id, name, country_code, currency_code,
             distance_unit, created_at)
         VALUES ($1, $2, $3, 'DE', 'EUR', 'km', now())",
    )
    .bind(business_unit_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(name)
    .execute(tx.conn())
    .await
    .expect("insert business unit");
    tx.commit().await.expect("commit");
    business_unit_id
}

/// Creates an organization with a random slug, for tests that only need its ID.
pub async fn any_organization(pool: &PgPool) -> OrganizationId {
    let slug = format!("org-{}", uuid::Uuid::new_v4().simple());
    create_organization(pool, &slug).await.0
}

/// Inserts a user. `email` is stored as given: pass it normalized.
pub async fn insert_user(
    pool: &PgPool,
    organization_id: OrganizationId,
    email: &str,
    role: OrgRole,
    password_hash: Option<&str>,
) -> UserId {
    let user_id = UserId::new();
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    sqlx::query(
        "INSERT INTO users (id, organization_id, email, display_name, password_hash, org_role,
             status, created_at)
         VALUES ($1, $2, $3, 'Test User', $4, $5, 'active', now())",
    )
    .bind(user_id.as_uuid())
    .bind(organization_id.as_uuid())
    .bind(email)
    .bind(password_hash)
    .bind(role.as_str())
    .execute(tx.conn())
    .await
    .expect("insert user");
    tx.commit().await.expect("commit");
    user_id
}

/// Sets a user's status directly (S1 has no deactivation API).
pub async fn set_user_status(pool: &PgPool, user_id: UserId, status: UserStatus) {
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    sqlx::query("UPDATE users SET status = $2 WHERE id = $1")
        .bind(user_id.as_uuid())
        .bind(status.as_str())
        .execute(tx.conn())
        .await
        .expect("update status");
    tx.commit().await.expect("commit");
}

/// A user's stored password hash, read in system scope.
pub async fn password_hash(pool: &PgPool, user_id: UserId) -> Option<String> {
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    let hash = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id.as_uuid())
        .fetch_one(tx.conn())
        .await
        .expect("read hash");
    tx.commit().await.expect("commit");
    hash
}

/// Every row of `table` as JSON text, read in system scope, sorted. Lets a test compare a
/// table before and after an operation.
pub async fn snapshot(pool: &PgPool, table: &str) -> Vec<String> {
    assert!(
        table.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
        "a plain table name"
    );
    let mut tx = SystemTx::begin(pool).await.expect("begin");
    let rows = sqlx::query_scalar(&format!(
        "SELECT row_to_json(t)::text FROM {table} t ORDER BY 1"
    ))
    .fetch_all(tx.conn())
    .await
    .expect("snapshot");
    tx.commit().await.expect("commit");
    rows
}

/// Wraps a [`PasswordHasher`] and counts verifications.
#[derive(Debug)]
pub struct CountingPasswords<P> {
    inner: P,
    verifications: AtomicUsize,
}

impl<P: PasswordHasher> CountingPasswords<P> {
    pub fn new(inner: P) -> Arc<Self> {
        Arc::new(Self {
            inner,
            verifications: AtomicUsize::new(0),
        })
    }

    /// Verifications so far.
    pub fn verifications(&self) -> usize {
        self.verifications.load(Ordering::SeqCst)
    }
}

impl<P: PasswordHasher> PasswordHasher for CountingPasswords<P> {
    fn hash(&self, password: &str) -> Result<String, HashingFailed> {
        self.inner.hash(password)
    }

    fn verify(&self, password: &str, stored: Option<&str>) -> Verification {
        self.verifications.fetch_add(1, Ordering::SeqCst);
        self.inner.verify(password, stored)
    }
}
