//! Pulseboard server.
//!
//! The device asks for one finished picture; everything needed to produce it
//! lives here. See `README.md` for the layout and
//! `../pulseboardfirmware/PROTOCOL.md` for the device contract.

pub mod cli;
pub mod clock;
pub mod config;
pub mod crypto;
pub mod data;
pub mod db;
pub mod error;
pub mod etag;
pub mod http;
pub mod metrics;
pub mod ota;
pub mod previews;
pub mod refresher;
pub mod registration;
pub mod render;
pub mod settings;
pub mod show;
pub mod sleep;
pub mod state;
pub mod token;
