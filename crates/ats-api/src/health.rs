//! Liveness (`/healthz`) and readiness (`/readyz`).

use std::future::Future;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use serde_json::{Value, json};

use crate::app::AppState;
use crate::error::ApiError;

/// Per-check timeouts. The checks run concurrently, so `/readyz` answers within the largest one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadinessConfig {
    pub database_timeout: Duration,
    pub migrations_timeout: Duration,
}

impl Default for ReadinessConfig {
    fn default() -> Self {
        Self {
            database_timeout: Duration::from_secs(2),
            migrations_timeout: Duration::from_secs(2),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Fail,
}

/// One readiness check result. It never carries the failure's cause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub name: &'static str,
    pub status: CheckStatus,
}

/// `GET /healthz`: the process is up. Checks no dependency.
pub async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// `GET /readyz`: the database answers and every embedded migration is applied.
pub async fn readyz(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let config = state.readiness;
    let pool = &state.pool;
    let (database, migrations) = tokio::join!(
        run_check("database", config.database_timeout, async {
            sqlx::query("SELECT 1").execute(pool).await.map(|_| true)
        }),
        run_check("migrations", config.migrations_timeout, async {
            ats_core::db::latest_applied_version(pool)
                .await
                .map(|applied| applied == Some(ats_core::db::latest_embedded_version()))
        }),
    );
    let checks = vec![database, migrations];
    if checks.iter().all(|c| c.status == CheckStatus::Pass) {
        Ok(Json(json!({ "status": "ready", "checks": checks })))
    } else {
        Err(ApiError::NotReady { checks })
    }
}

async fn run_check<E: std::fmt::Display>(
    name: &'static str,
    timeout: Duration,
    check: impl Future<Output = Result<bool, E>>,
) -> Check {
    let status = match tokio::time::timeout(timeout, check).await {
        Ok(Ok(true)) => CheckStatus::Pass,
        Ok(Ok(false)) => {
            tracing::warn!(check = name, "readiness check failed");
            CheckStatus::Fail
        }
        Ok(Err(err)) => {
            tracing::warn!(check = name, error = %err, "readiness check failed");
            CheckStatus::Fail
        }
        Err(_) => {
            tracing::warn!(
                check = name,
                timeout_ms = timeout.as_millis() as u64,
                "readiness check timed out"
            );
            CheckStatus::Fail
        }
    };
    Check { name, status }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_timeouts_keep_readyz_under_three_seconds() {
        let config = ReadinessConfig::default();
        assert!(config.database_timeout.max(config.migrations_timeout) < Duration::from_secs(3));
    }
}
