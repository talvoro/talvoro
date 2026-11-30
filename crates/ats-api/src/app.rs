//! Configuration, router, and startup.

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use ats_core::ai::{EnvCredentialResolver, GatewaySettings, SystemClock};
use ats_core::config::{ConfigError, DatabaseSettings, env_lookup, lookup_var, parse_var};
use ats_core::db::{self, DbError};
use ats_core::email::EmailSettings;
use ats_core::storage::{ConfiguredStore, StorageError, StorageSettings};
use ats_workers::{WorkerError, Workers};
use axum::Router;
use axum::extract::{DefaultBodyLimit, MatchedPath, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use sqlx::PgPool;
use tokio::net::TcpListener;
use tower_http::catch_panic::CatchPanicLayer;

use crate::error::{self, ApiError};
use crate::health::ReadinessConfig;
use crate::request_id::{self, RequestId};

/// API settings, parsed once at startup.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    pub database: DatabaseSettings,
    /// `TALVORO_LISTEN_ADDR`, default `0.0.0.0:8080`.
    pub listen_addr: SocketAddr,
    /// `TALVORO_MIGRATE_ON_START` (`true` or `false`), default `true`.
    pub migrate_on_start: bool,
    pub layers: LayerConfig,
    /// The LLM provider (`LLM_PROVIDER` and its variables). Parsed at startup so an unknown
    /// provider or an invalid value stops the process before it serves.
    pub llm: EnvCredentialResolver,
    /// The LLM gateway limits (`LLM_RATE_PER_MINUTE`, …).
    pub llm_limits: GatewaySettings,
    /// Transactional email (`EMAIL_BACKEND`, `EMAIL_FROM`, `SMTP_*`, `RESEND_*`). `None` when
    /// `EMAIL_BACKEND` is unset. Parsed at startup so an unknown backend or a missing value
    /// stops the process before it serves.
    pub email: Option<EmailSettings>,
    /// Object storage (`STORAGE_BACKEND`, `STORAGE_*`, `S3_*`, `AWS_*`). `None` when
    /// `STORAGE_BACKEND` is unset: no file can be stored or downloaded, and `/readyz` has no
    /// `storage` check. Parsed at startup so an unknown backend or a missing value stops the
    /// process before it serves.
    pub storage: Option<StorageSettings>,
}

impl ApiConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(env_lookup)
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let database = DatabaseSettings::from_lookup(&lookup)?;
        let listen_addr = parse_var(
            &lookup,
            "TALVORO_LISTEN_ADDR",
            SocketAddr::from(([0, 0, 0, 0], 8080)),
        )?;
        let migrate_on_start = match lookup_var(&lookup, "TALVORO_MIGRATE_ON_START").as_deref() {
            None | Some("true") => true,
            Some("false") => false,
            Some(_) => {
                return Err(ConfigError::Invalid {
                    name: "TALVORO_MIGRATE_ON_START",
                });
            }
        };
        let max_body_bytes = parse_var(
            &lookup,
            "TALVORO_MAX_BODY_BYTES",
            LayerConfig::default().max_body_bytes,
        )?;
        Ok(Self {
            database,
            listen_addr,
            migrate_on_start,
            layers: LayerConfig { max_body_bytes },
            llm: EnvCredentialResolver::from_lookup(&lookup)?,
            llm_limits: GatewaySettings::from_lookup(&lookup)?,
            email: EmailSettings::from_lookup(&lookup)?,
            storage: StorageSettings::from_lookup(&lookup)?,
        })
    }
}

/// Settings of the cross-cutting HTTP layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerConfig {
    /// `TALVORO_MAX_BODY_BYTES`, default 1 MiB.
    pub max_body_bytes: usize,
}

impl Default for LayerConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: 1024 * 1024,
        }
    }
}

/// Shared handler state.
#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub readiness: ReadinessConfig,
    /// The object store, when storage is configured.
    pub storage: Option<ConfiguredStore>,
}

impl AppState {
    /// State without object storage.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            readiness: ReadinessConfig::default(),
            storage: None,
        }
    }

    pub fn with_storage(mut self, storage: ConfiguredStore) -> Self {
        self.storage = Some(storage);
        self
    }
}

/// The API's routes, before the cross-cutting layers. Each one is in the OpenAPI document:
/// routes are added only in [`crate::openapi`].
pub fn routes() -> Router<AppState> {
    crate::openapi::routes()
}

/// The complete API: [`routes`] with state and [`with_layers`].
pub fn router(state: AppState, layers: LayerConfig) -> Router {
    with_layers(routes().with_state(state), layers)
}

/// Adds the layers every API router needs: unknown-route fallback, body limit, panic
/// recovery, Problem Details, request logging, and request IDs (outermost).
pub fn with_layers(router: Router, config: LayerConfig) -> Router {
    router
        .fallback(|| async { ApiError::NotFound })
        .layer(DefaultBodyLimit::max(config.max_body_bytes))
        .layer(CatchPanicLayer::custom(error::panic_response))
        .layer(middleware::from_fn(error::problem_details))
        .layer(middleware::from_fn(log_request))
        .layer(middleware::from_fn(request_id::request_id))
}

/// Logs one line per request with the route template, never the raw path or query, which may
/// contain identifiers a user typed. Health probes log at `debug` only.
async fn log_request(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned());
    let trace_id = request
        .extensions()
        .get::<RequestId>()
        .map(|id| id.as_str().to_owned())
        .unwrap_or_default();
    let started = Instant::now();
    let response = next.run(request).await;
    let route = route.as_deref().unwrap_or("<unmatched>");
    let status = response.status().as_u16();
    let latency_ms = started.elapsed().as_millis() as u64;
    if matches!(route, "/healthz" | "/readyz") {
        tracing::debug!(%method, route, status, latency_ms, trace_id, "request");
    } else {
        tracing::info!(%method, route, status, latency_ms, trace_id, "request");
    }
    response
}

/// Startup failures. The API never starts serving after one of these.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("cannot listen on the configured address")]
    Listen(#[source] std::io::Error),
    #[error("the HTTP server failed")]
    Serve(#[source] std::io::Error),
    #[error(transparent)]
    Workers(#[from] WorkerError),
    #[error("cannot set up the object store")]
    Storage(#[source] StorageError),
}

/// A connected, migrated API that has not bound its listener yet.
#[derive(Debug)]
pub struct PreparedApi {
    state: AppState,
    layers: LayerConfig,
}

impl PreparedApi {
    /// Builds the object store (it opens no connection), connects to the database and,
    /// unless disabled, applies every migration.
    pub async fn prepare(config: &ApiConfig) -> Result<Self, StartupError> {
        let storage = config
            .storage
            .as_ref()
            .map(|settings| settings.build(Arc::new(SystemClock)))
            .transpose()
            .map_err(StartupError::Storage)?;
        let pool = db::connect(&config.database).await?;
        if config.migrate_on_start {
            let report = db::migrate(&pool).await?;
            tracing::info!(applied = report.applied.len(), "migrations are up to date");
        }
        let mut state = AppState::new(pool);
        state.storage = storage;
        Ok(Self {
            state,
            layers: config.layers,
        })
    }

    pub fn router(&self) -> Router {
        router(self.state.clone(), self.layers)
    }

    /// Starts the job workers, then serves until `shutdown` resolves. On shutdown it finishes
    /// in-flight requests, stops the workers, and closes the pool. The job queue schema must
    /// exist: run the migrations first, at startup or with `ats-api migrate`.
    pub async fn serve(
        self,
        listener: TcpListener,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), StartupError> {
        let workers = match Workers::start(self.state.pool.clone()).await {
            Ok(workers) => workers,
            Err(err) => {
                self.state.pool.close().await;
                return Err(err.into());
            }
        };
        let app = self.router();
        if let Ok(addr) = listener.local_addr() {
            tracing::info!(%addr, "serving");
        }
        let served = axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await
            .map_err(StartupError::Serve);
        let stopped = workers.shutdown().await.map_err(StartupError::from);
        self.state.pool.close().await;
        served.and(stopped)
    }
}

/// Runs the API: prepare, then bind, then serve. Nothing listens before migrations succeed.
pub async fn run(
    config: ApiConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), StartupError> {
    let api = PreparedApi::prepare(&config).await?;
    let listener = TcpListener::bind(config.listen_addr)
        .await
        .map_err(StartupError::Listen)?;
    api.serve(listener, shutdown).await
}

/// `ats-api migrate`: applies every migration and returns.
pub async fn migrate_only(config: &DatabaseSettings) -> Result<(), StartupError> {
    let pool = db::connect(config).await?;
    let report = db::migrate(&pool).await;
    pool.close().await;
    let report = report?;
    tracing::info!(applied = report.applied.len(), "migrations are up to date");
    Ok(())
}
