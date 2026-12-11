//! Runtime configuration, read once from the environment at boot.
//!
//! Secrets (Shopify / Gorgias / Upcroft keys) belong here, sourced from the
//! environment — never hard-coded and never sent to the device.

use std::net::SocketAddr;

#[derive(Clone, Debug)]
pub struct Config {
    /// Address the HTTP server binds to. `PULSEBOARD_BIND`, default `127.0.0.1:8080`.
    pub bind_addr: SocketAddr,
    /// Fallback sleep when a screen response omits `X-Refresh-Seconds`.
    /// The protocol says the device defaults to 600; we send it explicitly.
    pub default_refresh_seconds: u32,
    /// Allow dev units to self-register via `POST /devices/register`.
    /// Off in production, where every unit is provisioned at the factory.
    pub allow_registration: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let bind_addr = std::env::var("PULSEBOARD_BIND")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| "127.0.0.1:8080".parse().unwrap());

        let default_refresh_seconds = std::env::var("PULSEBOARD_REFRESH_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(600);

        let allow_registration = std::env::var("PULSEBOARD_ALLOW_REGISTRATION")
            .map(|s| s != "0" && !s.eq_ignore_ascii_case("false"))
            .unwrap_or(true);

        Self {
            bind_addr,
            default_refresh_seconds,
            allow_registration,
        }
    }
}
