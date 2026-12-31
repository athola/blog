//! The web server: reads the settings, starts listening, connects to the
//! database, and serves the site until it is told to stop.

mod activity_sync;
mod config;
mod database;
mod feeds;
mod redirect;
mod router;
mod security;

use app::{db::Database, types::AppState};
use config::environment;
use leptos::config::get_configuration;
use router::{Ready, router};
use std::io::IsTerminal as _;
use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use surrealdb::Surreal;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    // For developers. A hosting platform sets the variables itself.
    let file = dotenvy::dotenv();
    start_logging();
    if let Err(error) = file
        && !error.not_found()
    {
        // The error for a bad line quotes it, and it may hold a password.
        if let dotenvy::Error::LineParse(..) = error {
            tracing::error!("A line of .env can't be read, so the rest is ignored");
        } else {
            tracing::error!("The rest of .env is ignored: {error}");
        }
    }
    match run().await {
        Ok(()) => {
            tracing::info!("Stopped");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Logs what `RUST_LOG` asks for, or else everything of ours in a debug build,
/// and what is worth knowing in a release build.
fn start_logging() {
    let default = if cfg!(debug_assertions) {
        "info,app=debug,server=debug"
    } else {
        "info"
    };
    let filter = environment("RUST_LOG").unwrap_or_else(|| default.to_string());
    tracing_subscriber::fmt()
        .with_file(true)
        .with_line_number(true)
        .with_ansi(std::io::stdout().is_terminal())
        .with_env_filter(EnvFilter::new(filter))
        .init();
}

/// Runs the server until it is told to stop.
///
/// # Errors
///
/// Says why it can't go on.
async fn run() -> Result<(), String> {
    let is_production = config::is_production(&environment);
    let mode = if is_production {
        "production"
    } else {
        "development"
    };
    tracing::info!("Starting in {mode} mode");
    let problems = config::check(&environment, is_production);
    for warning in &problems.warnings {
        tracing::warn!("{warning}");
    }
    for error in &problems.errors {
        tracing::error!("{error}");
    }
    if !problems.fatal.is_empty() {
        return Err(problems.fatal.join(" "));
    }

    let mut options = get_configuration(Some(&manifest()))
        .map_err(|error| format!("Leptos can't be configured: {error}"))?
        .leptos_options;
    options.site_addr = config::site_address(&environment, options.site_addr);
    let address = options.site_addr;

    // Listens before the database answers, so that the platform sees a live
    // process while it waits.
    let listener = TcpListener::bind(address)
        .await
        .map_err(|error| format!("Can't listen on {address}: {error}"))?;
    tracing::info!("Listening on http://{address}");

    let state = AppState {
        db: Database::new(Surreal::init()),
        leptos_options: options,
    };
    let ready = Ready::default();
    let background = tokio::spawn({
        let (db, ready) = (state.db.clone(), Arc::clone(&ready));
        async move {
            db.replace(database::connect(&environment).await);
            ready.store(true, Ordering::Release);
            activity_sync::spawn(&db);
            database::watch(db, &environment).await;
        }
    });
    let site =
        router(state, ready, is_production).into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, site).with_graceful_shutdown(told_to_stop());
    tokio::select! {
        result = server => result.map_err(|error| format!("The server failed: {error}")),
        // It has no end, so it can only have panicked.
        result = background => Err(format!("The database task ended: {result:?}")),
    }
}

/// The manifest with the Leptos settings, seen from the `server` crate, the
/// workspace root or `target/debug`.
fn manifest() -> String {
    environment("LEPTOS_CONFIG_PATH").unwrap_or_else(|| {
        ["../Cargo.toml", "Cargo.toml", "../../Cargo.toml"]
            .into_iter()
            .find(|path| Path::new(path).exists())
            .unwrap_or("Cargo.toml")
            .to_string()
    })
}

/// Waits for Ctrl+C or for the platform to stop the process.
async fn told_to_stop() {
    let mut terminate = signal(SignalKind::terminate()).expect("a signal can be listened for");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
    tracing::info!("Stopping");
}
