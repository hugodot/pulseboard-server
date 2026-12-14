//! Rendering: turn a screen's numbers into the 15,000 bytes the device draws.
//!
//! Everything here is pure: same numbers in, same bytes out. Layouts follow
//! the designed PNGs in `tests/designs`, which the tests compare against.

pub mod canvas;
pub mod font;
pub mod frame;
pub mod pack;
pub mod png;
pub mod screens;
