//! Talvoro HTTP API + MCP server entry point.
//!
//! `ats-api` serves the API. `ats-api migrate` applies the migrations and exits.

use std::process::ExitCode;

use ats_api::app::{self, ApiConfig};
use ats_core::config::DatabaseSettings;

// Scaffold: keeps the declared architectural dependency linked until this crate uses it.
use ats_workers as _;

const EXIT_STARTUP: u8 = 1;
const EXIT_CONFIG: u8 = 2;

fn main() -> ExitCode {
    init_logging();
    #[cfg(feature = "enterprise")]
    tracing::info!("starting {}", ats_ee::enterprise_banner());
    #[cfg(not(feature = "enterprise"))]
    tracing::info!("starting {}", ats_core::edition_name());

    let command = std::env::args().nth(1);
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("ats-api: cannot start the async runtime: {err}");
            return ExitCode::from(EXIT_STARTUP);
        }
    };
    match command.as_deref() {
        None => serve(&runtime),
        Some("migrate") => migrate(&runtime),
        Some(_) => {
            eprintln!("usage: ats-api [migrate]");
            ExitCode::from(EXIT_CONFIG)
        }
    }
}

fn serve(runtime: &tokio::runtime::Runtime) -> ExitCode {
    let config = match ApiConfig::from_env() {
        Ok(config) => config,
        Err(err) => return config_error(&err),
    };
    match runtime.block_on(app::run(config, shutdown_signal())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => startup_error(&err),
    }
}

fn migrate(runtime: &tokio::runtime::Runtime) -> ExitCode {
    let config = match DatabaseSettings::from_env() {
        Ok(config) => config,
        Err(err) => return config_error(&err),
    };
    match runtime.block_on(app::migrate_only(&config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => startup_error(&err),
    }
}

fn config_error(err: &ats_core::config::ConfigError) -> ExitCode {
    tracing::error!(error = %err, "invalid configuration");
    eprintln!("ats-api: configuration error: {err}");
    ExitCode::from(EXIT_CONFIG)
}

fn startup_error(err: &app::StartupError) -> ExitCode {
    tracing::error!(error = %err, "startup failed");
    eprintln!("ats-api: startup failed: {err}");
    ExitCode::from(EXIT_STARTUP)
}

fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    // The default hook prints the panic message, which may contain request data. Log the
    // location only; the panicking request still gets a 500 Problem Details response.
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        tracing::error!(location, "panic");
    }));
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}
