//! Parse the headers every device request carries into one typed struct.
//!
//! Common headers (PROTOCOL.md): `X-Device-Mac` (required), `X-Firmware-Version`.
//! Screen-only headers are optional here and read by the screen handler:
//! `Authorization: Bearer`, `X-Wake-Reason`, `If-None-Match`, and the battery/
//! Wi-Fi telemetry (`X-Battery-Mv`, `X-Battery-Percent`, `X-Charging`,
//! `X-Wifi-Rssi`).

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::devices::model::Telemetry;
use crate::error::AppError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeReason {
    Timer,
    Boot,
    ButtonRefresh,
    /// DOWN pressed: show the next screen.
    ButtonNext,
    Unknown,
}

impl WakeReason {
    fn parse(s: Option<&str>) -> Self {
        match s {
            Some("timer") => WakeReason::Timer,
            Some("boot") => WakeReason::Boot,
            Some("button_refresh") => WakeReason::ButtonRefresh,
            Some("button_next") => WakeReason::ButtonNext,
            Some(_) => WakeReason::Unknown,
            None => WakeReason::Timer,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DeviceHeaders {
    pub mac: String,
    pub firmware: Option<String>,
    pub bearer: Option<String>,
    pub wake_reason: WakeReason,
    pub if_none_match: Option<String>,
    pub telemetry: Telemetry,
}

impl<S: Send + Sync> FromRequestParts<S> for DeviceHeaders {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let h = parts.headers.clone();
        let get = |name: &str| h.get(name).and_then(|v| v.to_str().ok());

        let mac = get("x-device-mac")
            .ok_or_else(|| AppError::BadRequest("missing X-Device-Mac".into()))?
            .to_string();

        let bearer = get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(|t| t.trim().to_string());

        let telemetry = Telemetry {
            firmware: get("x-firmware-version").map(str::to_string),
            battery_mv: get("x-battery-mv").and_then(|v| v.parse().ok()),
            battery_percent: get("x-battery-percent").and_then(|v| v.parse().ok()),
            charging: get("x-charging").map(|v| v == "1"),
            wifi_rssi: get("x-wifi-rssi").and_then(|v| v.parse().ok()),
        };

        Ok(DeviceHeaders {
            mac,
            firmware: get("x-firmware-version").map(str::to_string),
            bearer,
            wake_reason: WakeReason::parse(get("x-wake-reason")),
            if_none_match: get("if-none-match").map(str::to_string),
            telemetry,
        })
    }
}
