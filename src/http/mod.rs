//! HTTP surface: the device endpoints, firmware downloads, the admin status
//! page, the merchant settings page and the about page.

pub mod about;
pub mod admin;
pub mod extract;
pub mod firmware;
pub mod html;
pub mod screen;
pub mod screens;
pub mod settings;

use axum::Router;
use axum::http::StatusCode;
use axum::response::Redirect;
use axum::routing::{get, post};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        // Anyone.
        .route("/", get(root))
        .route("/about", get(about::page))
        .route("/about/screens/{file}", get(about::screen))
        .route("/healthz", get(healthz))
        .route("/connectiontest", post(connection_test))
        // The device. It has one request; it never registers itself.
        .route("/devices/screens", get(screens::screens))
        // One screen at a time, for firmware before 0.5.0.
        .route("/devices/screen", get(screen::screen))
        .route("/firmware/{file}", get(firmware::firmware))
        // Us.
        .route("/admin", get(admin::page))
        .route("/admin/login", get(admin::login_page).post(admin::login))
        .route("/admin/logout", post(admin::logout))
        .route("/admin/devices", post(admin::register_device))
        // The shop owner, by a link we send them.
        .route("/s/{link}", get(settings::page).post(settings::save))
        .route("/s/{link}/preview/{screen}", get(settings::preview))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

// Nothing lives at the root itself. A visitor gets the about page.
async fn root() -> Redirect {
    Redirect::temporary("/about")
}

// Liveness probe.
async fn healthz() -> &'static str {
    "ok"
}

// The firmware's bench option "POST to a connection-test address" calls
// this to prove a device can reach the server. It only logs.
async fn connection_test() -> StatusCode {
    tracing::info!("connection test received");
    StatusCode::OK
}
