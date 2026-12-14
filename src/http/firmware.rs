//! `GET /firmware/<file>`: firmware app images for over-the-air updates.
//! Only names of the form `pulseboard-<version>.bin` are served.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::Response;

use crate::error::{AppError, AppResult};
use crate::ota;
use crate::state::AppState;

pub async fn firmware(
    State(state): State<AppState>,
    Path(file): Path<String>,
) -> AppResult<Response> {
    // This check is also what keeps the path inside the firmware folder.
    if ota::version_of_file(&file).is_none() {
        return Err(AppError::NotFound);
    }
    let bytes = tokio::fs::read(state.config.firmware_dir.join(&file))
        .await
        .map_err(|_| AppError::NotFound)?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(e.to_string()))
}
