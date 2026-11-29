//! Startup: configuration, migrations on start, and refusal to serve a diverged database.

mod common;

use std::process::{Command, Output};

use ats_api::app::{ApiConfig, PreparedApi, StartupError};
use ats_core::db::{self, DbError};
use ats_core::testing::TestDatabase;
use common::get;

fn config_for(test_db: &TestDatabase, migrate_on_start: bool) -> ApiConfig {
    let mut config = ApiConfig::from_lookup(|name| match name {
        "DATABASE_URL" => Some(test_db.url()),
        "TALVORO_MIGRATE_ON_START" => Some(migrate_on_start.to_string()),
        _ => None,
    })
    .expect("config");
    config.database = test_db.settings();
    config
}

fn api_binary(envs: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ats-api"));
    command.env_clear().args(args);
    if let Ok(path) = std::env::var("PATH") {
        command.env("PATH", path);
    }
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().expect("run ats-api")
}

async fn tamper_first_checksum(test_db: &TestDatabase) -> i64 {
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    db::migrate(&pool).await.expect("migrate");
    let version = db::embedded_versions().next().expect("a migration");
    sqlx::query("UPDATE _sqlx_migrations SET checksum = '\\x00'::bytea WHERE version = $1")
        .bind(version)
        .execute(&pool)
        .await
        .expect("tamper");
    pool.close().await;
    version
}

#[tokio::test]
async fn starting_on_an_empty_database_applies_every_migration() {
    let test_db = TestDatabase::create().await;

    let api = PreparedApi::prepare(&config_for(&test_db, true))
        .await
        .expect("prepare");

    let response = get(&api.router(), "/readyz").await;
    assert_eq!(response.status, 200, "{}", response.text);
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    assert_eq!(
        db::latest_applied_version(&pool).await.expect("latest"),
        Some(db::latest_embedded_version())
    );
    let vector: Option<String> =
        sqlx::query_scalar("SELECT extversion FROM pg_extension WHERE extname = 'vector'")
            .fetch_optional(&pool)
            .await
            .expect("query");
    assert!(vector.is_some());
    pool.close().await;
}

#[tokio::test]
async fn migrate_on_start_false_skips_migrations() {
    let test_db = TestDatabase::create().await;

    let api = PreparedApi::prepare(&config_for(&test_db, false))
        .await
        .expect("prepare");

    assert_eq!(get(&api.router(), "/readyz").await.status, 503);
}

#[tokio::test]
async fn a_diverged_database_stops_startup_with_the_version() {
    let test_db = TestDatabase::create().await;
    let version = tamper_first_checksum(&test_db).await;

    let err = PreparedApi::prepare(&config_for(&test_db, true))
        .await
        .expect_err("must not start");

    assert!(
        matches!(err, StartupError::Database(DbError::Diverged { version: v }) if v == version),
        "{err:?}"
    );
}

#[tokio::test]
async fn the_binary_exits_non_zero_on_a_diverged_database_before_listening() {
    let test_db = TestDatabase::create().await;
    let version = tamper_first_checksum(&test_db).await;
    // Reserve a port, release it, and make sure the API never binds it.
    let probe = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = probe.local_addr().expect("addr").to_string();
    drop(probe);

    let output = api_binary(
        &[
            ("DATABASE_URL", &test_db.url()),
            ("TALVORO_LISTEN_ADDR", &addr),
        ],
        &[],
    );

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("applied migration {version}")),
        "{stderr}"
    );
    assert!(
        std::net::TcpStream::connect(&addr).is_err(),
        "the API never listened"
    );
}

#[test]
fn a_missing_database_url_exits_non_zero_and_names_the_variable() {
    for args in [&[][..], &["migrate"][..]] {
        let output = api_binary(&[], args);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("DATABASE_URL"), "{stderr}");
    }
}

#[test]
fn an_invalid_variable_is_named_but_its_value_is_not_printed() {
    let output = api_binary(&[("DATABASE_URL", "mysql://user:pw-value@host/db")], &[]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("DATABASE_URL"), "{stderr}");
    assert!(!stderr.contains("pw-value"), "{stderr}");
}

#[tokio::test]
async fn the_migrate_command_applies_migrations_and_exits() {
    let test_db = TestDatabase::create().await;

    let output = api_binary(&[("DATABASE_URL", &test_db.url())], &["migrate"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    assert_eq!(
        db::latest_applied_version(&pool).await.expect("latest"),
        Some(db::latest_embedded_version())
    );
    pool.close().await;
}
