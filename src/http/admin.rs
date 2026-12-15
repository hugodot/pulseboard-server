//! `/admin`: one row per device, for answering "are the screens still
//! plugged in?", and `POST /admin/devices`, which registers a device with a
//! shop for the bench tool. Both behind the admin token.
//!
//! A person signs in at `/admin/login`: one box, the admin token. They get a
//! cookie for a week, so the token is never in an address. A tool sends the
//! token in the `Authorization` header instead.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::{Form, Json};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use super::html::{self, escape};
use crate::crypto::constant_time_eq;
use crate::db::devices::{self, Device, DeviceState};
use crate::db::shops::{self, Shop};
use crate::db::store::{self, SourceStatus};
use crate::error::{AppError, AppResult, Result};
use crate::registration;
use crate::state::AppState;

// A device that has not checked in for this long is flagged.
pub const SILENT_AFTER_HOURS: i64 = 2;
// A battery below this is flagged.
pub const LOW_BATTERY_PERCENT: i64 = 20;

// One device as the status page and `status` command show it.
pub struct DeviceStatus {
    pub device: Device,
    pub shop: Option<Shop>,
    // Hours since the last check-in. `None` if it has never checked in.
    pub silent_hours: Option<i64>,
    pub is_silent: bool,
    pub low_battery: bool,
    // When the shop's warehouse data was built.
    pub data_built: Option<DateTime<Utc>>,
    // Sources that are failing for the shop: `shopify: timed out`.
    pub errors: Vec<String>,
}

pub async fn statuses(state: &AppState) -> Result<Vec<DeviceStatus>> {
    let now = state.clock.now();
    let shops: HashMap<i64, Shop> = shops::list(&state.db)
        .await?
        .into_iter()
        .map(|s| (s.id, s))
        .collect();
    let mut sources: HashMap<i64, Vec<SourceStatus>> = HashMap::new();
    for id in shops.keys() {
        sources.insert(*id, store::source_statuses(&state.db, *id).await?);
    }
    let mut out = Vec::new();
    for device in devices::list(&state.db).await? {
        let shop = device.shop_id.and_then(|id| shops.get(&id)).cloned();
        let shop_sources = device.shop_id.and_then(|id| sources.get(&id));
        let silent_hours = device.last_seen_at.map(|at| (now - at).num_hours());
        let active = device.state != DeviceState::Revoked;
        out.push(DeviceStatus {
            // A device that never checked in is silent too, once it has a shop.
            is_silent: active
                && match device.last_seen_at {
                    Some(at) => now - at > Duration::hours(SILENT_AFTER_HOURS),
                    None => shop.is_some(),
                },
            low_battery: active
                && device
                    .last
                    .battery_percent
                    .is_some_and(|p| p < LOW_BATTERY_PERCENT),
            data_built: shop_sources
                .and_then(|s| s.iter().find(|s| s.source == "warehouse"))
                .and_then(|s| s.build_time),
            errors: shop_sources
                .map(|all| {
                    all.iter()
                        .filter(|s| s.failing_since().is_some())
                        .map(|s| format!("{}: {}", s.source, s.last_error.clone().unwrap_or_default()))
                        .collect()
                })
                .unwrap_or_default(),
            silent_hours,
            shop,
            device,
        });
    }
    Ok(out)
}

// `3 h ago`, `12 min ago`, `2 days ago`.
pub fn ago(now: DateTime<Utc>, at: DateTime<Utc>) -> String {
    let minutes = (now - at).num_minutes().max(0);
    match minutes {
        0 => "just now".into(),
        1..=89 => format!("{minutes} min ago"),
        90..=2879 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}

// The cookie a signed-in browser carries.
const COOKIE: &str = "pulseboard_admin";
// A wrong token costs this long, which makes guessing slow.
const WRONG_TOKEN_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

// The admin token. With none set there is no admin page at all: "not found".
fn admin_token(state: &AppState) -> AppResult<&str> {
    state
        .config
        .admin_token
        .as_deref()
        .ok_or(AppError::NotFound)
}

// A tool proves itself with the token in the Authorization header.
fn has_token(state: &AppState, headers: &HeaderMap) -> AppResult<bool> {
    let expected = admin_token(state)?;
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    Ok(constant_time_eq(given, expected))
}

// The value of our cookie, if the browser sent one.
fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

// A person proves themselves with the cookie they got when they signed in.
async fn signed_in(state: &AppState, headers: &HeaderMap) -> AppResult<bool> {
    let token = admin_token(state)?;
    match session_cookie(headers) {
        Some(value) => Ok(store::admin_session_is_live(&state.db, value, token, state.clock.now()).await?),
        None => Ok(false),
    }
}

// The Set-Cookie line. Scripts cannot read the cookie, other sites cannot
// send it with a form, and over https it is never sent in the clear.
fn cookie_line(state: &AppState, value: &str, seconds: i64) -> String {
    let secure = if state.config.public_url.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    format!("{COOKIE}={value}; Path=/admin; Max-Age={seconds}; HttpOnly; SameSite=Lax{secure}")
}

// Admin pages change by the minute and sit behind a sign-in: never cached.
fn fresh(response: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], response).into_response()
}

fn sign_in_html(problem: Option<&str>) -> Html<String> {
    let mut body = String::from("<h1>Pulseboard admin</h1>");
    if let Some(text) = problem {
        body += &format!("<p class=\"note warn\">{}</p>", escape(text));
    }
    body += "<form method=\"post\" action=\"/admin/login\" id=\"signin\">\
             <label for=\"token\">Admin token</label>\
             <input type=\"password\" id=\"token\" name=\"token\" autocomplete=\"current-password\" autofocus required>\
             <div class=\"save\"><button type=\"submit\">Sign in</button></div></form>";
    html::page("Pulseboard admin", false, &body)
}

// `GET /admin/login`: the sign-in page. One box.
pub async fn login_page(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if signed_in(&state, &headers).await? {
        return Ok(Redirect::to("/admin").into_response());
    }
    Ok(fresh(sign_in_html(None)))
}

#[derive(Deserialize)]
pub struct SignIn {
    pub token: String,
}

// `POST /admin/login`: check the token and start a session.
pub async fn login(State(state): State<AppState>, Form(form): Form<SignIn>) -> AppResult<Response> {
    let expected = admin_token(&state)?;
    if !constant_time_eq(form.token.trim(), expected) {
        tracing::warn!("a wrong admin token was tried at /admin/login");
        tokio::time::sleep(WRONG_TOKEN_DELAY).await;
        return Ok(fresh((
            StatusCode::UNAUTHORIZED,
            sign_in_html(Some("That is not the admin token.")),
        )));
    }
    let value = store::create_admin_session(&state.db, expected, state.clock.now()).await?;
    let cookie = cookie_line(&state, &value, store::ADMIN_SESSION_DAYS * 24 * 60 * 60);
    tracing::info!("someone signed in to /admin");
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to("/admin")).into_response())
}

// `POST /admin/logout`: end the session and take the cookie back.
pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    admin_token(&state)?;
    if let Some(value) = session_cookie(&headers) {
        store::end_admin_session(&state.db, value).await?;
    }
    Ok((
        [(header::SET_COOKIE, cookie_line(&state, "", 0))],
        Redirect::to("/admin/login"),
    )
        .into_response())
}

// How often the open page fetches a fresh copy of itself.
pub const LIVE_SECONDS: u32 = 30;

// Keeps the admin page current without a reload. Every LIVE_SECONDS it
// fetches this same address again (the browser sends the sign-in cookie),
// and swaps in the new device table. It rests while the tab is in the
// background and catches up when the tab is looked at again. If the server
// cannot be reached it says so, and keeps showing the last table it got. If
// the sign-in has run out, the answer is the sign-in page: it goes there.
const LIVE_SCRIPT: &str = "<script>(function(){\
var every=30000,last=0,busy=false;\
function say(t,bad){var e=document.getElementById('live');if(e){e.textContent=t;e.className=bad?'warn':'soft';}}\
function tick(){if(busy||document.hidden)return;busy=true;\
fetch(location.href,{cache:'no-store',credentials:'same-origin'})\
.then(function(r){if(!r.ok)throw new Error(r.status);return r.text();})\
.then(function(h){var p=new DOMParser().parseFromString(h,'text/html'),d=p.getElementById('devices'),\
c=document.getElementById('devices');if(!d&&p.getElementById('signin')){location.href='/admin/login';return;}\
if(!d||!c)throw new Error('page');c.innerHTML=d.innerHTML;last=Date.now();\
say('Up to date at '+new Date().toLocaleTimeString()+'. This page updates itself every 30 seconds.',false);})\
.catch(function(){say('Could not reach the server just now. Showing the last update; trying again.',true);})\
.then(function(){busy=false;});}\
setInterval(tick,every);\
document.addEventListener('visibilitychange',function(){if(!document.hidden&&Date.now()-last>every)tick();});\
})();</script>";

pub async fn page_html(state: &AppState) -> Result<Html<String>> {
    let now = state.clock.now();
    let rows = statuses(state).await?;
    let example = state.warehouse.is_example();
    let silent = rows.iter().filter(|r| r.is_silent).count();
    let low = rows.iter().filter(|r| r.low_battery).count();

    // Everything inside #devices is replaced by the page's own script each
    // time it asks for a fresh copy. The heading and the "live" line stay.
    let mut body = String::from(
        "<form method=\"post\" action=\"/admin/logout\" style=\"float:right\"><button class=\"small\" type=\"submit\">Sign out</button></form>\
         <h1>Pulseboard devices</h1><p class=\"soft\" id=\"live\">This page updates itself.</p><div id=\"devices\">",
    );
    body += &format!(
        "<p>{} devices. <span class=\"{}\">{silent} silent for over {SILENT_AFTER_HOURS} hours.</span> \
         <span class=\"{}\">{low} under {LOW_BATTERY_PERCENT}% battery.</span></p>",
        rows.len(),
        if silent > 0 { "warn" } else { "soft" },
        if low > 0 { "warn" } else { "soft" },
    );
    if example {
        body += "<p class=\"note\">Every shop is showing example data. No warehouse is connected yet.</p>";
    }
    body += "<table><tr><th>Shop</th><th>Device</th><th>Last check-in</th><th>Battery</th><th>Signal</th>\
             <th>Firmware</th><th>Screen</th><th>Data</th><th>Problems</th></tr>";
    for r in &rows {
        let d = &r.device;
        let shop = match (&r.shop, d.state) {
            (_, DeviceState::Revoked) => "<span class=\"soft\">revoked</span>".to_string(),
            (Some(shop), _) => format!(
                "{}<br><span class=\"soft\">{}</span>",
                escape(&shop.name),
                escape(&shop.domain)
            ),
            (None, _) => "<span class=\"soft\">no shop</span>".to_string(),
        };
        let seen = match d.last_seen_at {
            Some(at) if r.is_silent => format!("<span class=\"warn\">{}</span>", ago(now, at)),
            Some(at) => ago(now, at),
            None if r.is_silent => "<span class=\"warn\">never</span>".into(),
            None => "never".into(),
        };
        let battery = match (d.last.battery_percent, d.last.battery_mv) {
            (Some(percent), mv) => {
                let text = format!(
                    "{percent}%{}{}",
                    mv.map(|m| format!(" ({m} mV)")).unwrap_or_default(),
                    if d.last.charging == Some(true) {
                        ", charging"
                    } else {
                        ""
                    }
                );
                if r.low_battery {
                    format!("<span class=\"warn\">{text}</span>")
                } else {
                    text
                }
            }
            _ => "-".into(),
        };
        let data = match (r.data_built, example, &r.shop) {
            (_, _, None) => "-".to_string(),
            (Some(_), true, _) => "example".into(),
            (Some(at), false, _) => ago(now, at),
            (None, _, _) => "<span class=\"warn\">none yet</span>".into(),
        };
        let problems = if r.errors.is_empty() {
            String::new()
        } else {
            format!(
                "<span class=\"warn\">{}</span>",
                r.errors
                    .iter()
                    .map(|e| escape(e))
                    .collect::<Vec<_>>()
                    .join("<br>")
            )
        };
        body += &format!(
            "<tr><td>{shop}</td><td>{}</td><td>{seen}</td><td>{battery}</td><td>{}</td><td>{}</td><td>{}</td><td>{data}</td><td>{problems}</td></tr>",
            escape(&d.mac),
            d.last
                .wifi_rssi
                .map(|r| format!("{r} dBm"))
                .unwrap_or_else(|| "-".into()),
            escape(d.last.firmware.as_deref().unwrap_or("-")),
            escape(d.current_screen.as_deref().unwrap_or("-")),
        );
    }
    body += "</table>";
    if rows.is_empty() {
        body += "<p class=\"soft\">No devices yet. Register one with <code>device register &lt;device ID&gt; &lt;shop domain&gt;</code>, or with <code>tools/provision.py</code> in the firmware project.</p>";
    }
    body += "</div>";
    body += LIVE_SCRIPT;
    Ok(html::page("Pulseboard devices", true, &body))
}

// `GET /admin`. A browser that has not signed in is sent to the sign-in page.
// The token in the address (`?token=`) no longer opens it.
pub async fn page(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if has_token(&state, &headers)? || signed_in(&state, &headers).await? {
        return Ok(fresh(page_html(&state).await?));
    }
    Ok(Redirect::to("/admin/login").into_response())
}

// What the bench tool sends to register the device plugged in to it.
#[derive(Deserialize)]
pub struct RegisterDevice {
    // The device's ID: its Wi-Fi MAC.
    pub device_id: String,
    // The shop's domain. The shop must exist already.
    pub shop: String,
}

#[derive(Serialize)]
pub struct RegisteredDevice {
    pub device_id: String,
    pub shop: String,
    pub shop_name: String,
    // In this reply and nowhere else: the server keeps only its hash.
    pub device_token: String,
    // The device was registered before; its old token no longer works.
    pub replaced: bool,
}

// `POST /admin/devices` (PROTOCOL.md section 1): register a device with a
// shop and hand back its token, once. `tools/provision.py` calls this and
// writes the token straight onto the device.
pub async fn register_device(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<RegisterDevice>) -> AppResult<(StatusCode, Json<RegisteredDevice>)> {
    // A tool, so the token itself, in the Authorization header. A browser's
    // sign-in cookie does not count here.
    if !has_token(&state, &headers)? {
        return Err(AppError::Unauthorized);
    }
    let done = registration::register(&state, &request.device_id, &request.shop).await?;
    Ok((
        StatusCode::CREATED,
        Json(RegisteredDevice {
            device_id: done.device.mac,
            shop: done.shop.domain,
            shop_name: done.shop.name,
            device_token: done.token,
            replaced: done.replaced,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_script_matches_its_interval() {
        // The interval is written out in the script and in its message.
        assert!(LIVE_SCRIPT.contains(&format!("every={}", LIVE_SECONDS * 1000)));
        assert!(LIVE_SCRIPT.contains(&format!("every {LIVE_SECONDS} seconds")));
        // It must not be able to end the script block early.
        assert_eq!(LIVE_SCRIPT.matches("</script>").count(), 1);
    }

    #[test]
    fn ago_reads_naturally() {
        let now = Utc::now();
        assert_eq!(ago(now, now), "just now");
        assert_eq!(ago(now, now - Duration::minutes(12)), "12 min ago");
        assert_eq!(ago(now, now - Duration::hours(3)), "3 h ago");
        assert_eq!(ago(now, now - Duration::days(3)), "3 days ago");
    }
}
