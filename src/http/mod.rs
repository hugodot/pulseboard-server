//! HTTP surface: the router and the device-facing handlers.

pub mod extract;
pub mod health;
pub mod pair;
pub mod register;
pub mod screen;

use std::sync::atomic::Ordering;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/connectiontest", post(connectiontest))
        .route("/healthz", get(health::healthz))
        .route("/devices/register", post(register::register))
        .route("/devices/screen", get(screen::screen))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

pub async fn connectiontest(State(state): State<AppState>) -> StatusCode {
    state.connected.store(true, Ordering::Relaxed);
    StatusCode::OK
}

pub async fn root(State(state): State<AppState>) -> &'static str {
    if state.connected.load(Ordering::Relaxed) {
        "true"
    } else {
        "false"
    }
}
