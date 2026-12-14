//! Shared application state, cloned into every handler. All fields are cheap
//! to clone.

use std::sync::Arc;
use std::time::Duration;

use sqlx::SqlitePool;

use crate::clock::{Clock, SystemClock};
use crate::config::Config;
use crate::data::fixture::FixtureWarehouse;
use crate::data::google_ads::GoogleAds;
use crate::data::meta::Meta;
use crate::data::shopify::Shopify;
use crate::data::warehouse::Warehouse;
use crate::db;
use crate::error::{Error, Result};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: SqlitePool,
    /// Every shop reads the example warehouse for now. A real Upcroft
    /// connection is another implementation of the same trait.
    pub warehouse: Arc<dyn Warehouse>,
    pub clock: Arc<dyn Clock>,
    pub meta: Arc<Meta>,
    pub google: Arc<GoogleAds>,
    pub shopify: Arc<Shopify>,
}

impl AppState {
    /// Open the database and build the connectors.
    pub async fn build(config: Config) -> Result<Self> {
        let db = db::open(&config.database).await?;
        Self::assemble(
            config,
            db,
            Arc::new(FixtureWarehouse::new()),
            Arc::new(SystemClock),
        )
    }

    /// Put a state together from parts. Tests pass their own clock and
    /// warehouse.
    pub fn assemble(
        config: Config,
        db: SqlitePool,
        warehouse: Arc<dyn Warehouse>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .user_agent("Pulseboard-Server")
            .build()
            .map_err(|e| Error::Upstream(format!("could not set up the HTTP client: {e}")))?;
        Ok(Self {
            db,
            warehouse,
            clock,
            meta: Arc::new(Meta::new(http.clone())),
            google: Arc::new(GoogleAds::new(http.clone(), config.google.clone())),
            shopify: Arc::new(Shopify::new(http, config.shopify.clone())),
            config: Arc::new(config),
        })
    }
}
