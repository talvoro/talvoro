//! Test helpers: throwaway PostgreSQL databases, the Mailpit harness, and the S3 test bucket.
//! Enabled with the `test-support` feature.

pub mod mailpit;
pub mod s3;

use std::str::FromStr;

use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection};

use crate::config::DatabaseSettings;

/// An empty database created for one test and dropped when the value is dropped.
///
/// The server comes from `TEST_DATABASE_URL`, or `DATABASE_URL` when that is unset. The role
/// needs the `CREATEDB` privilege.
pub struct TestDatabase {
    admin: PgConnectOptions,
    admin_url: String,
    name: String,
}

impl TestDatabase {
    pub async fn create() -> Self {
        let admin_url = admin_url();
        let admin = PgConnectOptions::from_str(&admin_url)
            .expect("TEST_DATABASE_URL is a valid PostgreSQL URL");
        let name = format!("talvoro_t_{}", uuid::Uuid::new_v4().simple());
        let mut conn = PgConnection::connect_with(&admin)
            .await
            .expect("connect to the test database server (TEST_DATABASE_URL)");
        conn.execute(format!(r#"CREATE DATABASE "{name}""#).as_str())
            .await
            .expect("create a throwaway test database (the role needs CREATEDB)");
        let _ = conn.close().await;
        Self {
            admin,
            admin_url,
            name,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn connect_options(&self) -> PgConnectOptions {
        self.admin.clone().database(&self.name)
    }

    /// A `postgres://` URL for this database, for child processes that read `DATABASE_URL`.
    pub fn url(&self) -> String {
        replace_database(&self.admin_url, &self.name)
    }

    pub fn settings(&self) -> DatabaseSettings {
        DatabaseSettings::new(self.connect_options())
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let admin = self.admin.clone();
        let name = std::mem::take(&mut self.name);
        // Drop may run inside a Tokio runtime, which cannot block; use a separate thread.
        let dropped = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build a runtime to drop the test database");
            runtime.block_on(async move {
                let mut conn = PgConnection::connect_with(&admin).await?;
                conn.execute(format!(r#"DROP DATABASE IF EXISTS "{name}" WITH (FORCE)"#).as_str())
                    .await?;
                conn.close().await
            })
        })
        .join();
        if !std::thread::panicking() {
            dropped
                .expect("drop thread")
                .expect("drop the throwaway test database");
        }
    }
}

fn admin_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .expect("set TEST_DATABASE_URL (or DATABASE_URL) to a PostgreSQL 17 server for integration tests")
}

/// Replaces the database name (the URL path) and keeps the query, such as `?host=/run/socket`.
fn replace_database(url: &str, database: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let (scheme, rest) = base.split_once("://").unwrap_or(("postgres", base));
    let authority = rest
        .split_once('/')
        .map_or(rest, |(authority, _)| authority);
    match query {
        Some(query) => format!("{scheme}://{authority}/{database}?{query}"),
        None => format!("{scheme}://{authority}/{database}"),
    }
}

#[cfg(test)]
mod tests {
    use super::replace_database;

    #[test]
    fn replaces_only_the_database_name() {
        assert_eq!(
            replace_database("postgres://u:p@h:5432/old", "new"),
            "postgres://u:p@h:5432/new"
        );
        assert_eq!(
            replace_database("postgres://u:p@localhost/old?host=/run/pg", "new"),
            "postgres://u:p@localhost/new?host=/run/pg"
        );
        assert_eq!(
            replace_database("postgresql://h", "new"),
            "postgresql://h/new"
        );
    }
}
