//! Runtime configuration, read once from the environment at start.
//!
//! Secrets belong here, sourced from the environment: never hard-coded,
//! never logged, never sent to a device.

use std::net::SocketAddr;
use std::path::PathBuf;

use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Config {
    // `PULSEBOARD_BIND`, default `127.0.0.1:8080`.
    pub bind_addr: SocketAddr,
    // `PULSEBOARD_DB`, default `pulseboard.db` in the working directory.
    pub database: String,
    // `PULSEBOARD_PUBLIC_URL`: how the outside world reaches this server,
    // without a trailing slash. Used in settings links and firmware
    // addresses.
    pub public_url: String,
    // `PULSEBOARD_ADMIN_TOKEN`: the password for `/admin`, and for
    // registering devices from the bench (`POST /admin/devices`). Unset =
    // neither exists.
    pub admin_token: Option<String>,
    // `PULSEBOARD_REFRESH_SECONDS`: sleep between wake-ups, default 600.
    pub default_refresh_seconds: u32,
    // `PULSEBOARD_FIRMWARE_DIR`: folder of firmware app images for
    // over-the-air updates, default `firmware`.
    pub firmware_dir: PathBuf,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let bind_addr: SocketAddr = match var("PULSEBOARD_BIND") {
            Some(v) => v
                .parse()
                .map_err(|_| Error::Invalid(format!("PULSEBOARD_BIND is not an address: {v}")))?,
            None => "127.0.0.1:8080".parse().expect("valid default"),
        };
        let default_refresh_seconds = match var("PULSEBOARD_REFRESH_SECONDS") {
            Some(v) => v
                .parse()
                .map_err(|_| Error::Invalid("PULSEBOARD_REFRESH_SECONDS is not a number".into()))?,
            None => 600,
        };
        let public_url = var("PULSEBOARD_PUBLIC_URL")
            .unwrap_or_else(|| format!("http://{bind_addr}"))
            .trim_end_matches('/')
            .to_string();
        Ok(Self {
            bind_addr,
            database: var("PULSEBOARD_DB").unwrap_or_else(|| "pulseboard.db".into()),
            public_url,
            admin_token: var("PULSEBOARD_ADMIN_TOKEN"),
            default_refresh_seconds,
            firmware_dir: var("PULSEBOARD_FIRMWARE_DIR")
                .unwrap_or_else(|| "firmware".into())
                .into(),
        })
    }

    // A configuration for tests: in-memory database.
    pub fn for_tests() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".parse().expect("valid"),
            database: ":memory:".into(),
            public_url: "https://pulseboard.test".into(),
            admin_token: Some("admin-test-token".into()),
            default_refresh_seconds: 600,
            firmware_dir: "firmware".into(),
        }
    }
}
