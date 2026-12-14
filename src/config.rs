//! Runtime configuration, read once from the environment at start.
//!
//! Secrets belong here, sourced from the environment: never hard-coded,
//! never logged, never sent to a device.

use std::net::SocketAddr;
use std::path::PathBuf;

use crate::crypto::MasterKey;
use crate::error::{Error, Result};

/// The shop development units are linked to unless told otherwise.
pub const EXAMPLE_SHOP: &str = "example-store.myshopify.com";

/// An OAuth app's id and secret.
#[derive(Clone)]
pub struct OAuthApp {
    pub client_id: String,
    pub client_secret: String,
}

impl std::fmt::Debug for OAuthApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OAuthApp({}, ..)", self.client_id)
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// `PULSEBOARD_BIND`, default `127.0.0.1:8080`.
    pub bind_addr: SocketAddr,
    /// `PULSEBOARD_DB`, default `pulseboard.db` in the working directory.
    pub database: String,
    /// `PULSEBOARD_MASTER_KEY`: 64 hex characters. Needed to store or read
    /// any store credential. The server runs without it on example data.
    pub master_key: Option<MasterKey>,
    /// `PULSEBOARD_PUBLIC_URL`: how the outside world reaches this server,
    /// without a trailing slash. Used in settings links, OAuth and firmware
    /// addresses.
    pub public_url: String,
    /// `PULSEBOARD_ADMIN_TOKEN`: the password for `/admin`. Unset = no admin
    /// page.
    pub admin_token: Option<String>,
    /// `PULSEBOARD_ALLOW_REGISTRATION`: let development units register
    /// themselves. Must be 0 in production.
    pub allow_registration: bool,
    /// `PULSEBOARD_REFRESH_SECONDS`: sleep between wake-ups, default 600.
    pub default_refresh_seconds: u32,
    /// `PULSEBOARD_FIRMWARE_DIR`: folder of firmware app images for
    /// over-the-air updates, default `firmware`.
    pub firmware_dir: PathBuf,
    /// `PULSEBOARD_DEV_SHOP`: the shop a development unit is linked to when
    /// it registers, so a bench device shows screens with no extra step.
    /// Unset, that is a built-in example shop ([`EXAMPLE_SHOP`]), made on
    /// first use. Set to a shop's domain to use that shop, or to `none` to
    /// leave new units unlinked (they then show a pair code).
    pub dev_shop: Option<String>,
    /// OAuth apps: `META_APP_ID` / `META_APP_SECRET`,
    /// `GOOGLE_ADS_CLIENT_ID` / `GOOGLE_ADS_CLIENT_SECRET`,
    /// `SHOPIFY_API_KEY` / `SHOPIFY_API_SECRET`.
    pub meta: Option<OAuthApp>,
    pub google: Option<OAuthApp>,
    pub shopify: Option<OAuthApp>,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn flag(name: &str, default: bool) -> bool {
    var(name)
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(default)
}

fn oauth_app(id: &str, secret: &str) -> Option<OAuthApp> {
    Some(OAuthApp {
        client_id: var(id)?,
        client_secret: var(secret)?,
    })
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let bind_addr: SocketAddr = match var("PULSEBOARD_BIND") {
            Some(v) => v
                .parse()
                .map_err(|_| Error::Invalid(format!("PULSEBOARD_BIND is not an address: {v}")))?,
            None => "127.0.0.1:8080".parse().expect("valid default"),
        };
        let master_key = var("PULSEBOARD_MASTER_KEY")
            .map(|v| MasterKey::from_hex(&v))
            .transpose()?;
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
            master_key,
            public_url,
            admin_token: var("PULSEBOARD_ADMIN_TOKEN"),
            allow_registration: flag("PULSEBOARD_ALLOW_REGISTRATION", true),
            default_refresh_seconds,
            firmware_dir: var("PULSEBOARD_FIRMWARE_DIR")
                .unwrap_or_else(|| "firmware".into())
                .into(),
            dev_shop: match var("PULSEBOARD_DEV_SHOP") {
                None => Some(EXAMPLE_SHOP.to_string()),
                Some(v) if v.eq_ignore_ascii_case("none") => None,
                Some(v) => Some(v),
            },
            meta: oauth_app("META_APP_ID", "META_APP_SECRET"),
            google: oauth_app("GOOGLE_ADS_CLIENT_ID", "GOOGLE_ADS_CLIENT_SECRET"),
            shopify: oauth_app("SHOPIFY_API_KEY", "SHOPIFY_API_SECRET"),
        })
    }

    /// A configuration for tests: in-memory database, nothing connected.
    pub fn for_tests() -> Self {
        Self {
            bind_addr: "127.0.0.1:0".parse().expect("valid"),
            database: ":memory:".into(),
            master_key: Some(MasterKey::from_hex(&"0f".repeat(32)).expect("valid test key")),
            public_url: "https://pulseboard.test".into(),
            admin_token: Some("admin-test-token".into()),
            allow_registration: true,
            default_refresh_seconds: 600,
            firmware_dir: "firmware".into(),
            dev_shop: None,
            meta: None,
            google: None,
            shopify: None,
        }
    }
}
