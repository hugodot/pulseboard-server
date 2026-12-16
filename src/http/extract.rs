//! Parse the headers every device request carries into one typed struct.
//!
//! Common headers (PROTOCOL.md): `X-Device-Mac` (required) and
//! `X-Firmware-Version`. The screen request adds `Authorization: Bearer`,
//! `X-Wake-Reason`, `If-None-Match`, and the battery and Wi-Fi telemetry
//! (`X-Battery-Mv`, `X-Battery-Percent`, `X-Charging`, `X-Wifi-Rssi`).

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::db::devices::Telemetry;
use crate::error::AppError;

// Why the device woke up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeReason {
    // The normal wake-up. Also assumed when the header is missing.
    Timer,
    // Power-on or reset.
    Boot,
    // OK pressed: refresh now.
    ButtonRefresh,
    // DOWN pressed: show the next screen.
    ButtonNext,
    // A reason this server does not know. Treated like a timer.
    Other,
}

impl WakeReason {
    fn parse(text: Option<&str>) -> Self {
        match text {
            None | Some("timer") => WakeReason::Timer,
            Some("boot") => WakeReason::Boot,
            Some("button_refresh") => WakeReason::ButtonRefresh,
            Some("button_next") => WakeReason::ButtonNext,
            Some(_) => WakeReason::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DeviceHeaders {
    pub mac: String,
    pub bearer: Option<String>,
    pub wake: WakeReason,
    pub if_none_match: Option<String>,
    // `X-Max-Screens`: the most screens the device can keep at once.
    pub max_screens: Option<u32>,
    // `X-Screen-Index`: which of the screens it holds is on the panel now,
    // counting from 0. The device keeps its own place; we only record it.
    // (Firmware 0.5.0 sends `X-Screens-Shown` instead. It is ignored.)
    pub screen_index: Option<u32>,
    pub telemetry: Telemetry,
}

impl<S: Send + Sync> FromRequestParts<S> for DeviceHeaders {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let h = &parts.headers;
        let get = |name: &str| h.get(name).and_then(|v| v.to_str().ok()).map(str::trim);

        let mac = get("x-device-mac")
            .filter(|m| !m.is_empty())
            .ok_or_else(|| AppError::BadRequest("missing X-Device-Mac".into()))?
            .to_string();
        let bearer = get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(|t| t.trim().to_string());
        // A short text copied from the device: cut it so nothing long is stored.
        let short = |v: &str| v.chars().take(32).collect::<String>();

        Ok(DeviceHeaders {
            mac,
            bearer,
            wake: WakeReason::parse(get("x-wake-reason")),
            if_none_match: get("if-none-match").map(str::to_string),
            max_screens: get("x-max-screens").and_then(|v| v.parse().ok()),
            screen_index: get("x-screen-index").and_then(|v| v.parse().ok()),
            telemetry: Telemetry {
                firmware: get("x-firmware-version").map(short),
                battery_mv: get("x-battery-mv").and_then(|v| v.parse().ok()),
                battery_percent: get("x-battery-percent").and_then(|v| v.parse().ok()),
                charging: get("x-charging").map(|v| v == "1"),
                wifi_rssi: get("x-wifi-rssi").and_then(|v| v.parse().ok()),
                wake_reason: get("x-wake-reason").map(short),
            },
        })
    }
}
