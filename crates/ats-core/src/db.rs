//! PostgreSQL pool and the embedded migration runner.

use std::collections::BTreeSet;

use sqlx::PgPool;
use sqlx::migrate::{Migrate, MigrateError, Migrator};
use sqlx::postgres::PgPoolOptions;

use crate::config::DatabaseSettings;

/// The SQL files in `migrations/`, embedded in the binary at compile time.
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Database failures. `Display` never includes driver text, host names, or credentials; the
/// driver error stays reachable through `source()` for the server log.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The database cannot be reached within the acquire timeout.
    #[error("the database is unavailable")]
    Unavailable(#[source] sqlx::Error),
    /// A migration failed. Its transaction was rolled back.
    #[error("migration {version} failed")]
    Migration {
        version: i64,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    /// The database has an applied migration that differs from (or is missing in) the embedded set.
    #[error("applied migration {version} does not match the embedded migrations")]
    Diverged { version: i64 },
    /// Any other database failure.
    #[error("a database operation failed")]
    Query(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl From<sqlx::Error> for DbError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::PoolTimedOut
            | sqlx::Error::PoolClosed
            | sqlx::Error::WorkerCrashed => Self::Unavailable(err),
            // The job queue's migrator reports through `sqlx::Error`.
            sqlx::Error::Migrate(migrate) => (*migrate).into(),
            other => Self::Query(Box::new(other)),
        }
    }
}

impl From<MigrateError> for DbError {
    fn from(err: MigrateError) -> Self {
        match err {
            MigrateError::VersionMismatch(version) | MigrateError::VersionMissing(version) => {
                Self::Diverged { version }
            }
            MigrateError::Dirty(version) => Self::Migration {
                version,
                source: None,
            },
            MigrateError::ExecuteMigration(source, version) => Self::Migration {
                version,
                source: Some(Box::new(source)),
            },
            MigrateError::Execute(source) => source.into(),
            other => Self::Query(Box::new(other)),
        }
    }
}

/// What one [`migrate`] call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    /// Versions of `migrations/` this runner applied, in order. Empty when another runner
    /// already applied them. The job queue's own migrations are not listed.
    pub applied: Vec<i64>,
}

/// Creates the pool and opens one connection to prove the database is reachable.
/// Does not run migrations.
pub async fn connect(settings: &DatabaseSettings) -> Result<PgPool, DbError> {
    pool_options(settings)
        .connect_with(settings.connect_options.expose().clone())
        .await
        .map_err(DbError::Unavailable)
}

/// Creates the pool without connecting. Connections open on first use.
pub fn connect_lazy(settings: &DatabaseSettings) -> PgPool {
    pool_options(settings).connect_lazy_with(settings.connect_options.expose().clone())
}

fn pool_options(settings: &DatabaseSettings) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
}

/// Embedded migration versions, in the order they are applied.
pub fn embedded_versions() -> impl Iterator<Item = i64> {
    MIGRATOR
        .iter()
        .filter(|m| m.migration_type.is_up_migration())
        .map(|m| m.version)
}

/// The newest embedded migration version.
pub fn latest_embedded_version() -> i64 {
    embedded_versions().max().unwrap_or_default()
}

/// The newest successfully applied migration version, or `None` on a database that was never
/// migrated.
pub async fn latest_applied_version(pool: &PgPool) -> Result<Option<i64>, DbError> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(pool)
        .await?;
    if !exists {
        return Ok(None);
    }
    Ok(
        sqlx::query_scalar("SELECT max(version) FROM _sqlx_migrations WHERE success")
            .fetch_one(pool)
            .await?,
    )
}

/// Applies pending migrations: first `migrations/`, then the Underway job queue's migrations
/// (schema `underway`).
///
/// Safe to run from several processes at once: runners serialize on a PostgreSQL advisory lock,
/// so the second one waits for the first and then finds nothing to do. The lock lives on a
/// dedicated connection that is closed afterwards, so a failed run can never leave it held.
pub async fn migrate(pool: &PgPool) -> Result<MigrationReport, DbError> {
    let mut conn = pool.acquire().await?;
    let conn_ref = &mut *conn;
    let result = migrate_locked(conn_ref).await;
    // Closing the session also releases the advisory lock if any step above failed.
    let _ = conn.close().await;
    result
}

async fn migrate_locked(conn: &mut sqlx::PgConnection) -> Result<MigrationReport, DbError> {
    // Advisory locks are re-entrant per session: `run_direct` takes and releases the same lock
    // again, and the outer hold keeps the before/after snapshot consistent.
    conn.lock().await?;
    conn.ensure_migrations_table().await?;
    let before = applied_set(conn).await?;
    MIGRATOR.run_direct(conn).await?;
    let after = applied_set(conn).await?;
    // Still under our lock: concurrent runners never race on `CREATE SCHEMA underway`.
    underway::run_migrations(&mut *conn).await?;
    conn.unlock().await?;
    Ok(MigrationReport {
        applied: after.difference(&before).copied().collect(),
    })
}

async fn applied_set(conn: &mut sqlx::PgConnection) -> Result<BTreeSet<i64>, DbError> {
    Ok(conn
        .list_applied_migrations()
        .await?
        .into_iter()
        .map(|m| m.version)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_migration_enables_vector() {
        let first = MIGRATOR.iter().next().expect("at least one migration");
        assert!(
            first.sql.contains("CREATE EXTENSION IF NOT EXISTS vector"),
            "the first migration must enable pgvector"
        );
    }

    #[test]
    fn display_never_contains_driver_text() {
        let err = DbError::from(sqlx::Error::Protocol("host db.internal user admin".into()));
        assert_eq!(err.to_string(), "a database operation failed");
        let err = DbError::from(MigrateError::VersionMismatch(42));
        assert_eq!(
            err.to_string(),
            "applied migration 42 does not match the embedded migrations"
        );
    }
}
