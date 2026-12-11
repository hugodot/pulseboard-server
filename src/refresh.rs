//! How long to tell the device to sleep (`X-Refresh-Seconds`).
//!
//! The protocol clamps the value to 60 s .. 24 h and treats a missing header as
//! 600. We always send it explicitly.
//!
//! TODO(refresh): quiet hours. At night, send the seconds until morning in the
//! shop's timezone so the device sleeps through (protocol's worked example:
//! at 10 PM send the seconds until 7 AM). Needs a tz lookup per shop — add a
//! timezone crate when this lands.

pub const MIN_SECONDS: u32 = 60;
pub const MAX_SECONDS: u32 = 24 * 60 * 60;

/// Seconds the device should sleep before its next screen request.
pub fn seconds_for(_shop: Option<&str>, default_seconds: u32) -> u32 {
    default_seconds.clamp(MIN_SECONDS, MAX_SECONDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_protocol_bounds() {
        assert_eq!(seconds_for(None, 0), MIN_SECONDS);
        assert_eq!(seconds_for(None, 600), 600);
        assert_eq!(seconds_for(None, 999_999), MAX_SECONDS);
    }
}
