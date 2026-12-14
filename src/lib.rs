//! Pulseboard server.
//!
//! The device asks for one finished picture; everything needed to produce it
//! lives here. See `README.md` for the layout and
//! `../pulseboardfirmware/PROTOCOL.md` for the device contract.

pub mod clock;
pub mod config;
pub mod crypto;
pub mod data;
pub mod db;
pub mod error;
pub mod metrics;
pub mod render;
pub mod settings;
pub mod token;
