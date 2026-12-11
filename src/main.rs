//! Pulseboard server entry point.
//!
//! Boots tracing, loads config from the environment, builds the shared
//! [`AppState`], and serves the device-facing HTTP API until Ctrl-C.

mod config;
mod data;
mod devices;
mod error;
mod etag;
mod http;
mod refresh;
mod render;
mod state;

use std::net::SocketAddr;

use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() {
    fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = config::Config::from_env();
    let addr: SocketAddr = config.bind_addr;

    let state = state::AppState::new(config);
    let app = http::router(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind listener");
    tracing::info!(%addr, "pulseboard server listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
