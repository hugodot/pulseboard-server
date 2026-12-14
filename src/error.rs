//! Errors. `Error` is what the server's own code returns; `AppError` is what
//! an HTTP handler returns, mapped to the status codes the protocol defines.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

#[derive(Debug)]
pub enum Error {
    Db(sqlx::Error),
    Io(std::io::Error),
    Json(serde_json::Error),
    /// A call to an outside service failed. The message never holds a secret.
    Upstream(String),
    /// The caller asked for something that cannot be: a bad argument, a
    /// missing shop.
    Invalid(String),
    /// Encryption or decryption failed, or the master key is missing.
    Crypto(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database: {e}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Json(e) => write!(f, "JSON: {e}"),
            Error::Upstream(m) | Error::Invalid(m) | Error::Crypto(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Error::Db(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // reqwest can put the URL in its message, and a URL can carry a
        // token. Drop it.
        Error::Upstream(e.without_url().to_string())
    }
}

pub fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

/// The one error type handlers return. Bodies are terse: the device never
/// reads them.
#[derive(Debug)]
pub enum AppError {
    /// Malformed or missing required headers/body.
    BadRequest(String),
    /// Unknown, revoked, or missing token. Protocol: a development unit
    /// re-registers, a factory unit shows "Needs our help".
    Unauthorized,
    /// Route or resource not found.
    NotFound,
    /// Anything unexpected. The device counts a failure and retries sooner.
    Internal(String),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::BadRequest(m) => write!(f, "bad request: {m}"),
            AppError::Unauthorized => write!(f, "unauthorized"),
            AppError::NotFound => write!(f, "not found"),
            AppError::Internal(_) => write!(f, "internal error"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<Error> for AppError {
    fn from(e: Error) -> Self {
        match e {
            Error::Invalid(m) => AppError::BadRequest(m),
            other => AppError::Internal(other.to_string()),
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(format!("database: {e}"))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = match &self {
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::Unauthorized => StatusCode::UNAUTHORIZED,
            AppError::NotFound => StatusCode::NOT_FOUND,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        if let AppError::Internal(msg) = &self {
            tracing::error!(error = %msg, "request failed");
        }
        (status, self.to_string()).into_response()
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;
