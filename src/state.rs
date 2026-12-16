//! Shared application state, cloned into every handler. All fields are cheap
//! to clone.

use std::sync::Arc;

use sqlx::SqlitePool;

use crate::clock::{Clock, SystemClock};
use crate::config::Config;
use crate::data::fixture::FixtureWarehouse;
use crate::data::warehouse::Warehouse;
use crate::db;
use crate::error::Result;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: SqlitePool,
    // Every shop reads the example warehouse for now. A real Upcroft
    // connection is another implementation of the same trait.
    pub warehouse: Arc<dyn Warehouse>,
    pub clock: Arc<dyn Clock>,
}

impl AppState {
    // Open the database and set up the warehouse.
    pub async fn build(config: Config) -> Result<Self> {
        let db = db::open(&config.database).await?;
        Ok(Self::assemble(
            config,
            db,
            Arc::new(FixtureWarehouse::new()),
            Arc::new(SystemClock),
        ))
    }

    // Put a state together from parts. Tests pass their own clock and
    // warehouse.
    pub fn assemble(config: Config, db: SqlitePool, warehouse: Arc<dyn Warehouse>, clock: Arc<dyn Clock>) -> Self {
        Self {
            config: Arc::new(config),
            db,
            warehouse,
            clock,
        }
    }
}
