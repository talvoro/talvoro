//! ATS-001 S8a, REL-01 and ADR 0003 §4: every `api_keys` repository query filters explicitly on
//! the transaction's organization, and the system-scope key lookup accepts exactly the keys that
//! may authenticate. Proven on a real PostgreSQL 17 database: the repository functions run in a
//! tenant transaction where row-level security lets every row through, so only the queries' own
//! filters keep another organization's keys out.

use std::time::Duration;

use ats_core::auth::OrgRole;
use ats_core::auth::api_keys::{self, ApiKeyToken};
use ats_core::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use ats_core::db;
use ats_core::ids::{ApiKeyId, OrganizationId, UserId};
use ats_core::repo;
use ats_core::repo::api_keys::NewApiKey;
use ats_core::testing::{self, TestDatabase};
use jiff::Timestamp;
use sqlx::PgPool;

fn now() -> Timestamp {
    "2026-12-01T10:00:00Z".parse().unwrap()
}

fn later(by: u64) -> Timestamp {
    now() + Duration::from_secs(by)
}

async fn migrated(test_db: &TestDatabase) -> PgPool {
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    db::migrate(&pool).await.expect("migrate");
    pool
}

async fn organization(pool: &PgPool, slug: &str) -> (OrganizationId, UserId) {
    let (id, _) = testing::create_organization(pool, slug).await;
    let owner = testing::insert_user(
        pool,
        id,
        &format!("owner@{slug}.example"),
        OrgRole::Owner,
        None,
    )
    .await;
    (id, owner)
}

#[tokio::test]
async fn every_key_query_filters_on_the_transactions_organization() {
    let test_db = TestDatabase::create().await;
    let pool = migrated(&test_db).await;
    let (a, a_owner) = organization(&pool, "keys-a").await;
    let (b, b_owner) = organization(&pool, "keys-b").await;
    let a_key = testing::api_keys::insert_api_key(
        &pool,
        a,
        a_owner,
        "Shared name",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;
    let b_key = testing::api_keys::insert_api_key(
        &pool,
        b,
        b_owner,
        "Shared name",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;
    let only_b = testing::api_keys::insert_api_key(
        &pool,
        b,
        b_owner,
        "Only in b",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;

    let mut tx = testing::tenant_tx_without_row_level_security(&pool, a).await;
    // Row-level security really is open in this transaction.
    assert_eq!(testing::count_rows(&mut tx, "api_keys").await, 3);
    let listed = repo::api_keys::list(&mut tx).await.unwrap();
    assert_eq!(
        listed.iter().map(|k| k.id).collect::<Vec<_>>(),
        [a_key.id],
        "the organization filter of list"
    );
    assert!(
        repo::api_keys::get(&mut tx, b_key.id)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        repo::api_keys::get(&mut tx, a_key.id)
            .await
            .unwrap()
            .unwrap()
            .display_prefix,
        a_key.token.display_prefix()
    );
    assert!(
        repo::api_keys::name_taken(&mut tx, "Shared name")
            .await
            .unwrap()
    );
    assert!(
        !repo::api_keys::name_taken(&mut tx, "Only in b")
            .await
            .unwrap()
    );
    // Revoking another organization's key changes nothing.
    assert!(
        !repo::api_keys::revoke(&mut tx, b_key.id, later(1))
            .await
            .unwrap()
    );
    assert!(
        repo::api_keys::revoke(&mut tx, a_key.id, later(1))
            .await
            .unwrap()
    );
    // A second revocation keeps the first time.
    assert!(
        !repo::api_keys::revoke(&mut tx, a_key.id, later(2))
            .await
            .unwrap()
    );
    let revoked = repo::api_keys::get(&mut tx, a_key.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(revoked.revoked_at, Some(later(1)));
    tx.commit().await.unwrap();

    let mut tx = testing::tenant_tx(&pool, b).await;
    for key in [&b_key, &only_b] {
        let stored = repo::api_keys::get(&mut tx, key.id).await.unwrap().unwrap();
        assert_eq!(stored.revoked_at, None);
    }
    tx.commit().await.unwrap();

    // Every tenant query of the module ran above.
    let ran = testing::recorded_queries();
    for marker in [
        "FROM api_keys\nWHERE /*tenant*/organization_id = $1 AND id = $2",
        "FROM api_keys\nWHERE /*tenant*/organization_id = $1\nORDER BY",
        "AND name = $2 AND revoked_at IS NULL",
        "UPDATE api_keys SET revoked_at",
    ] {
        assert!(
            ran.iter().any(|query| query.contains(marker)),
            "not exercised: {marker}"
        );
    }
}

#[tokio::test]
async fn the_database_keeps_a_keys_creator_and_unit_in_its_organization() {
    let test_db = TestDatabase::create().await;
    let pool = migrated(&test_db).await;
    let (a, a_owner) = organization(&pool, "fk-a").await;
    let (b, b_owner) = organization(&pool, "fk-b").await;
    let b_unit = testing::create_business_unit(&pool, b, "B unit").await;
    for (created_by, grant) in [
        (b_owner, ApiKeyGrant::OrganizationAdmin),
        (
            a_owner,
            ApiKeyGrant::BusinessUnit {
                business_unit_id: b_unit,
                role: BusinessUnitRole::Recruiter,
            },
        ),
    ] {
        let token = ApiKeyToken::generate();
        let mut tx = testing::tenant_tx(&pool, a).await;
        let result = repo::api_keys::create(
            &mut tx,
            &NewApiKey {
                id: ApiKeyId::new(),
                token: &token,
                name: "Cross",
                grant,
                created_by,
                now: now(),
                expires_at: None,
            },
        )
        .await;
        assert!(result.is_err(), "{grant:?} by {created_by}");
    }
}

#[tokio::test]
async fn only_a_live_key_with_its_own_secret_authenticates() {
    let test_db = TestDatabase::create().await;
    let pool = migrated(&test_db).await;
    let (org, owner) = organization(&pool, "auth-keys").await;
    let unit = testing::create_business_unit(&pool, org, "Unit").await;
    let grant = ApiKeyGrant::BusinessUnit {
        business_unit_id: unit,
        role: BusinessUnitRole::HiringManager,
    };
    let key = testing::api_keys::insert_api_key(
        &pool,
        org,
        owner,
        "Live",
        grant,
        now(),
        Some(later(3600)),
    )
    .await;

    let principal = api_keys::authenticate(&pool, key.token.expose(), now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(principal.api_key_id, key.id);
    assert_eq!(principal.organization_id(), org);
    assert_eq!(principal.grant, grant);
    assert_eq!(principal.created_by, owner);

    // The same key ID with another secret, a key nobody issued, and garbage.
    let other = ApiKeyToken::generate();
    let forged = format!(
        "tlv_{}_{}",
        key.token.key_id(),
        other.expose().rsplit('_').next().unwrap()
    );
    for bad in [forged.as_str(), other.expose(), "tlv_", ""] {
        assert!(
            api_keys::authenticate(&pool, bad, now())
                .await
                .unwrap()
                .is_none(),
            "{bad}"
        );
    }
    // Expired at its expiry.
    assert!(
        api_keys::authenticate(&pool, key.token.expose(), later(3599))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        api_keys::authenticate(&pool, key.token.expose(), later(3600))
            .await
            .unwrap()
            .is_none()
    );
    // Revoked at once.
    let mut tx = testing::tenant_tx(&pool, org).await;
    repo::api_keys::revoke(&mut tx, key.id, later(10))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(
        api_keys::authenticate(&pool, key.token.expose(), later(11))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn use_is_recorded_at_most_once_a_minute() {
    let test_db = TestDatabase::create().await;
    let pool = migrated(&test_db).await;
    let (org, owner) = organization(&pool, "used-keys").await;
    let key = testing::api_keys::insert_api_key(
        &pool,
        org,
        owner,
        "Used",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;
    let last_used = || async {
        let mut tx = testing::tenant_tx(&pool, org).await;
        let stored = repo::api_keys::get(&mut tx, key.id).await.unwrap().unwrap();
        tx.commit().await.unwrap();
        stored.last_used_at
    };
    assert_eq!(last_used().await, None);
    for (at, expected) in [(0, 0), (59, 0), (60, 60), (61, 60), (180, 180)] {
        api_keys::authenticate(&pool, key.token.expose(), later(at))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(last_used().await, Some(later(expected)), "at {at}");
    }
}

#[tokio::test]
async fn concurrent_authentication_records_at_most_one_use_and_never_goes_backwards() {
    let test_db = TestDatabase::create().await;
    let pool = migrated(&test_db).await;
    let (org, owner) = organization(&pool, "racing-keys").await;
    let key = testing::api_keys::insert_api_key(
        &pool,
        org,
        owner,
        "Racing key",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;

    // Count affected rows, including redundant writes of the same timestamp.
    sqlx::raw_sql(
        "CREATE TABLE key_use_writes (last_used_at timestamptz NOT NULL);
         CREATE FUNCTION count_key_use_write() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             INSERT INTO key_use_writes VALUES (NEW.last_used_at);
             RETURN NEW;
         END
         $$;
         CREATE TRIGGER count_key_use_writes AFTER UPDATE OF last_used_at ON api_keys
         FOR EACH ROW EXECUTE FUNCTION count_key_use_write();",
    )
    .execute(&pool)
    .await
    .unwrap();

    for (newest, older) in [(later(120), later(120)), (later(240), later(239))] {
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('talvoro.system_access', 'on', true)")
            .execute(&mut *blocker)
            .await
            .unwrap();
        sqlx::query("SELECT id FROM api_keys WHERE organization_id = $1 AND id = $2 FOR UPDATE")
            .bind(org.as_uuid())
            .bind(key.id.as_uuid())
            .fetch_one(&mut *blocker)
            .await
            .unwrap();
        let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *blocker)
            .await
            .unwrap();
        let second_can_start = tokio::sync::Barrier::new(2);
        let first = api_keys::authenticate(&pool, key.token.expose(), newest);
        let second = async {
            second_can_start.wait().await;
            api_keys::authenticate(&pool, key.token.expose(), older).await
        };
        let release = async {
            testing::until_waiters_on(&pool, pid, 1).await;
            second_can_start.wait().await;
            testing::until_waiters_on(&pool, pid, 2).await;
            blocker.commit().await.unwrap();
        };
        let (first, second, ()) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(first, second, release)
        })
        .await
        .expect("both authentications reached the key row lock");
        assert_eq!(first.unwrap().unwrap().api_key_id, key.id);
        assert_eq!(second.unwrap().unwrap().api_key_id, key.id);
        let writes: i64 = sqlx::query_scalar("SELECT count(*) FROM key_use_writes")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(writes, 1, "one write per burst");
        sqlx::query("TRUNCATE key_use_writes")
            .execute(&pool)
            .await
            .unwrap();
        let mut tx = testing::tenant_tx(&pool, org).await;
        let stored = repo::api_keys::get(&mut tx, key.id).await.unwrap().unwrap();
        assert_eq!(stored.last_used_at, Some(newest));
        tx.commit().await.unwrap();
    }
}
