//! The shop owner's settings page, at `/s/<link>`.
//!
//! There is no account and no password: we send the owner a link with a
//! long random token in it, and can revoke it. The page is plain HTML that
//! works on a phone. A saved change is in the numbers straight away and on
//! the device at its next wake-up.

use std::collections::HashSet;

use axum::Form;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};

use super::html::{self, escape};
use crate::data::ads::accounts;
use crate::data::example;
use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::{AppError, AppResult};
use crate::metrics::{Needs, ScreenKind};
use crate::refresher;
use crate::render::png;
use crate::settings::Settings;
use crate::show;
use crate::state::AppState;

/// The shop a link opens. An unknown or revoked link is a plain 404.
pub async fn shop_for(state: &AppState, link: &str) -> AppResult<Shop> {
    let shop_id = store::shop_for_settings_link(&state.db, link)
        .await?
        .ok_or(AppError::NotFound)?;
    shops::by_id(&state.db, shop_id)
        .await?
        .ok_or(AppError::NotFound)
}

fn checked(on: bool) -> &'static str {
    if on { " checked" } else { "" }
}

fn optional<T: ToString>(value: Option<T>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

/// The shop's own Gorgias tags, for the "where is my order?" picker.
async fn gorgias_tags(state: &AppState, shop: &Shop) -> Vec<String> {
    let rows = state
        .warehouse
        .query(shop, include_str!("../metrics/sql/gorgias_tags.sql"), &[])
        .await;
    rows.unwrap_or_default()
        .iter()
        .filter_map(|r| r.text("tag_name").ok())
        .collect()
}

async fn render(
    state: &AppState,
    shop: &Shop,
    link: &str,
    settings: &Settings,
    notice: Option<(&str, bool)>,
) -> AppResult<Html<String>> {
    let link = escape(link);
    let mut b = format!(
        "<h1>{}</h1><p class=\"soft\">Your Pulseboard settings. Changes reach the screen at its next update, within about 10 minutes.</p>",
        escape(&shop.name)
    );
    if let Some((text, is_error)) = notice {
        b += &format!(
            "<p class=\"note{}\">{}</p>",
            if is_error { " warn" } else { "" },
            escape(text)
        );
    }
    b += &format!("<form method=\"post\" action=\"/s/{link}\">");

    // Screens: chosen ones first in their order, then the rest.
    let available = show::available(state, shop, settings).await?;
    b += "<h2>Screens</h2><p class=\"soft\">Tick the screens you want and put them in order. The DOWN button on the device steps through them.</p><ol class=\"screens\" id=\"screens\">";
    let rest = ScreenKind::ALL
        .into_iter()
        .filter(|k| !settings.screens.contains(k));
    for kind in settings.screens.iter().copied().chain(rest) {
        let chosen = settings.screens.contains(&kind);
        let hint = match kind.needs() {
            Needs::AdAccount if !available.contains(&kind) => {
                " <span class=\"soft\">(shows once Meta or Google Ads is connected)</span>"
            }
            Needs::Shopify if !available.contains(&kind) => {
                " <span class=\"soft\">(shows once Shopify is connected)</span>"
            }
            _ => "",
        };
        b += &format!(
            "<li><input type=\"hidden\" name=\"order\" value=\"{key}\">\
             <input type=\"checkbox\" name=\"show\" value=\"{key}\" id=\"show_{key}\"{}>\
             <span class=\"grow\"><label for=\"show_{key}\" style=\"margin:0\"><strong>{}</strong>{hint}</label>\
             <span class=\"soft\">{}</span></span>\
             <button type=\"button\" class=\"small\" onclick=\"move(this,-1)\" aria-label=\"Move up\">&#9650;</button>\
             <button type=\"button\" class=\"small\" onclick=\"move(this,1)\" aria-label=\"Move down\">&#9660;</button></li>",
            checked(chosen),
            escape(kind.title()),
            escape(kind.summary()),
            key = kind.key(),
        );
    }
    b += "</ol>";

    b += "<h2>Shipping</h2>";
    b += &format!(
        "<label for=\"handling_days\">Handling time, in days. An order is late when it is paid and not shipped after this long.</label><input type=\"number\" id=\"handling_days\" name=\"handling_days\" min=\"1\" max=\"30\" value=\"{}\">",
        settings.handling_days
    );
    b += &format!(
        "<label for=\"ship_cutoff\">Orders ship by</label><input type=\"time\" id=\"ship_cutoff\" name=\"ship_cutoff\" value=\"{}\">",
        escape(&settings.ship_cutoff)
    );

    b += "<h2>Where is my order? tickets</h2><p class=\"soft\">Tick the Gorgias tags your team puts on these tickets. Tickets whose subject asks where an order is are counted too.</p>";
    let mut tags = gorgias_tags(state, shop).await;
    for tag in &settings.wismo_tags {
        if !tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            tags.push(tag.clone());
        }
    }
    tags.sort();
    for (i, tag) in tags.iter().enumerate() {
        let on = settings
            .wismo_tags
            .iter()
            .any(|t| t.eq_ignore_ascii_case(tag));
        b += &format!(
            "<div class=\"check\"><input type=\"checkbox\" name=\"wismo_tag\" value=\"{}\" id=\"tag_{i}\"{}><label for=\"tag_{i}\" style=\"margin:0\">{}</label></div>",
            escape(tag),
            checked(on),
            escape(tag)
        );
    }

    b += "<h2>Support</h2>";
    b += &format!(
        "<label for=\"reply_goal_minutes\">First reply goal, in minutes</label><input type=\"number\" id=\"reply_goal_minutes\" name=\"reply_goal_minutes\" min=\"1\" max=\"1440\" value=\"{}\">",
        settings.reply_goal_minutes
    );

    b += "<h2>Quiet hours</h2><p class=\"soft\">Overnight the screen stops updating, which saves battery. Times are in your store's time zone.</p>";
    b += &format!(
        "<div class=\"check\"><input type=\"checkbox\" name=\"quiet_hours\" id=\"quiet_hours\"{}><label for=\"quiet_hours\" style=\"margin:0\">Use quiet hours</label></div>",
        checked(settings.quiet_hours)
    );
    b += &format!(
        "<label for=\"quiet_start\">From</label><input type=\"time\" id=\"quiet_start\" name=\"quiet_start\" value=\"{}\">",
        escape(&settings.quiet_start)
    );
    b += &format!(
        "<label for=\"quiet_end\">Until</label><input type=\"time\" id=\"quiet_end\" name=\"quiet_end\" value=\"{}\">",
        escape(&settings.quiet_end)
    );

    let t = &settings.thresholds;
    b += "<h2>When a screen should shout</h2><p class=\"soft\">A screen past its limit turns its header black. Leave a box empty for no limit.</p>";
    for (name, label, value) in [
        (
            "late_orders",
            "More late orders than",
            optional(t.late_orders),
        ),
        (
            "first_reply_minutes",
            "First reply slower than, in minutes",
            optional(t.first_reply_minutes),
        ),
        (
            "wismo_today",
            "More \"where is my order?\" tickets today than",
            optional(t.wismo_today),
        ),
        (
            "refund_rate_percent",
            "Refund rate above, in percent",
            optional(t.refund_rate_percent),
        ),
        (
            "rating_below",
            "Support rating below, out of 5",
            optional(t.rating_below),
        ),
    ] {
        b += &format!(
            "<label for=\"{name}\">{}</label><input type=\"number\" step=\"any\" min=\"0\" id=\"{name}\" name=\"{name}\" value=\"{value}\">",
            escape(label)
        );
    }
    b += &format!(
        "<div class=\"check\"><input type=\"checkbox\" name=\"ad_return_below_target\" id=\"ad_return_below_target\"{}><label for=\"ad_return_below_target\" style=\"margin:0\">Ad return under its target</label></div>",
        checked(t.ad_return_below_target)
    );

    b += "<h2>Advertising</h2>";
    b += &format!(
        "<label for=\"ad_return_target\">Ad return target: sales per 1 of ad spend</label><input type=\"number\" step=\"0.1\" min=\"0.1\" max=\"100\" id=\"ad_return_target\" name=\"ad_return_target\" value=\"{}\">",
        settings.ad_return_target
    );
    b += "<div class=\"save\"><button type=\"submit\">Save</button></div></form>";

    // Connections sit outside the settings form: each is its own action.
    b += "<h2>Connected accounts</h2><p class=\"soft\">Read-only. Ad spend comes from Meta and Google; visits and conversion come from Shopify.</p>";
    let connected = store::credential_kinds(&state.db, shop.id).await?;
    let config = &state.config;
    for (provider, title, set_up) in [
        ("meta", "Meta Ads", config.meta.is_some()),
        ("google_ads", "Google Ads", config.google.is_some()),
        ("shopify", "Shopify", config.shopify.is_some()),
    ] {
        b += &format!("<p><strong>{title}</strong>: ");
        match connected.iter().find(|(kind, _)| kind == provider) {
            Some((_, detail)) => {
                let names: Vec<String> = accounts(detail).iter().map(|a| escape(&a.name)).collect();
                b += if example::is_example(detail) {
                    "connected to example data.".to_string()
                } else if names.is_empty() {
                    "connected.".to_string()
                } else {
                    format!("connected ({}).", names.join(", "))
                }
                .as_str();
                b += &format!(
                    " <form method=\"post\" action=\"/s/{link}/disconnect/{provider}\" style=\"display:inline\"><button class=\"small\" type=\"submit\">Disconnect</button></form>"
                );
            }
            None if set_up && config.master_key.is_some() => {
                b += &format!(
                    "not connected. <a href=\"/s/{link}/connect/{provider}\">Connect {title}</a>"
                );
            }
            None => b += "<span class=\"soft\">not available yet.</span>",
        }
        b += "</p>";
    }

    b += "<h2>Your screens now</h2><div class=\"previews\">";
    if available.is_empty() {
        b += "<p class=\"soft\">Your numbers are being fetched. Reload in a minute.</p>";
    }
    for kind in &available {
        b += &format!(
            "<img src=\"/s/{link}/preview/{}.png\" width=\"400\" height=\"300\" alt=\"{}\" loading=\"lazy\">",
            kind.key(),
            escape(kind.title())
        );
    }
    b += "</div>";
    b += "<script>function move(b,d){var li=b.closest('li'),ol=li.parentNode;\
          if(d<0&&li.previousElementSibling)ol.insertBefore(li,li.previousElementSibling);\
          if(d>0&&li.nextElementSibling)ol.insertBefore(li.nextElementSibling,li);}</script>";
    Ok(html::page(&format!("{} settings", shop.name), false, &b))
}

#[derive(serde::Deserialize)]
pub struct Notice {
    saved: Option<String>,
    connected: Option<String>,
    disconnected: Option<String>,
    error: Option<String>,
}

pub async fn page_handler(state: &AppState, link: &str, notice: Notice) -> AppResult<Html<String>> {
    let shop = shop_for(state, link).await?;
    let settings = shops::settings(&state.db, shop.id).await?;
    let notice = if notice.saved.is_some() {
        Some((
            "Saved. Your screen picks this up at its next update.",
            false,
        ))
    } else if notice.connected.is_some() {
        Some((
            "Connected. The new numbers appear within a few minutes.",
            false,
        ))
    } else if notice.disconnected.is_some() {
        Some(("Disconnected.", false))
    } else if notice.error.is_some() {
        Some((
            "That did not work. Nothing was changed. Please try again, or write to us.",
            true,
        ))
    } else {
        None
    };
    render(state, &shop, link, &settings, notice).await
}

pub async fn page(
    State(state): State<AppState>,
    Path(link): Path<String>,
    Query(notice): Query<Notice>,
) -> AppResult<Html<String>> {
    page_handler(&state, &link, notice).await
}

/// Read the posted form on top of the shop's current settings.
pub fn settings_from_form(current: &Settings, form: &[(String, String)]) -> Settings {
    let one = |name: &str| form.iter().find(|(k, _)| k == name).map(|(_, v)| v.trim());
    let many = |name: &str| -> Vec<&str> {
        form.iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
            .collect()
    };
    let number = |name: &str| one(name).and_then(|v| v.parse::<f64>().ok());
    // An empty threshold box means "no limit".
    let limit = |name: &str| number(name).filter(|v| *v >= 0.0);

    let mut s = current.clone();
    // The rows arrive in the order the owner left them; keep the ticked ones.
    let shown: HashSet<&str> = many("show").into_iter().collect();
    s.screens = many("order")
        .into_iter()
        .filter(|key| shown.contains(key))
        .filter_map(ScreenKind::from_key)
        .collect();
    if let Some(v) = number("handling_days") {
        s.handling_days = v.max(0.0) as u32;
    }
    if let Some(v) = one("ship_cutoff") {
        s.ship_cutoff = v.chars().take(5).collect();
    }
    s.wismo_tags = many("wismo_tag")
        .into_iter()
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect();
    s.quiet_hours = one("quiet_hours").is_some();
    if let Some(v) = one("quiet_start") {
        s.quiet_start = v.chars().take(5).collect();
    }
    if let Some(v) = one("quiet_end") {
        s.quiet_end = v.chars().take(5).collect();
    }
    if let Some(v) = number("reply_goal_minutes") {
        s.reply_goal_minutes = v.max(0.0) as u32;
    }
    if let Some(v) = number("ad_return_target") {
        s.ad_return_target = v;
    }
    s.thresholds.late_orders = limit("late_orders").map(|v| v as u32);
    s.thresholds.first_reply_minutes = limit("first_reply_minutes").map(|v| v as u32);
    s.thresholds.wismo_today = limit("wismo_today").map(|v| v as u32);
    s.thresholds.refund_rate_percent = limit("refund_rate_percent");
    s.thresholds.rating_below = limit("rating_below");
    s.thresholds.ad_return_below_target = one("ad_return_below_target").is_some();
    s
}

pub async fn save(
    State(state): State<AppState>,
    Path(link): Path<String>,
    Form(form): Form<Vec<(String, String)>>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    let current = shops::settings(&state.db, shop.id).await?;
    let wanted = settings_from_form(&current, &form);
    if let Err(error) = shops::save_settings(&state.db, shop.id, &wanted).await {
        // Show what was typed, with the reason it was refused.
        let html = render(
            &state,
            &shop,
            &link,
            &wanted,
            Some((&error.to_string(), true)),
        )
        .await?;
        return Ok((StatusCode::BAD_REQUEST, html).into_response());
    }
    // Handling time and tags change the numbers themselves: work them out
    // again now, so the device's next wake-up has them.
    refresher::refresh_shop(&state, &shop, true).await;
    tracing::info!(shop = %shop.domain, "settings saved");
    Ok(Redirect::to(&format!("/s/{link}?saved=1")).into_response())
}

/// `GET /s/<link>/preview/<screen>.png`: the screen as the device shows it.
pub async fn preview(
    State(state): State<AppState>,
    Path((link, file)): Path<(String, String)>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    let kind = file
        .strip_suffix(".png")
        .and_then(ScreenKind::from_key)
        .ok_or(AppError::NotFound)?;
    let settings = shops::settings(&state.db, shop.id).await?;
    let snapshot = store::snapshot(&state.db, shop.id, kind)
        .await?
        .ok_or(AppError::NotFound)?;
    let (_, canvas) = show::draw(&state, &shop, &settings, &snapshot, state.clock.now());
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(png::encode(&canvas.into_screen())))
        .map_err(|e| AppError::Internal(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_form_sets_order_choice_and_limits() {
        let posted = form(&[
            ("order", "sales_today"),
            ("show", "sales_today"),
            ("order", "late_orders"),
            ("order", "response"),
            ("show", "response"),
            ("handling_days", "3"),
            ("ship_cutoff", "15:30"),
            ("wismo_tag", "order-status"),
            ("wismo_tag", "parcel-chase"),
            ("quiet_start", "21:00"),
            ("quiet_end", "06:30"),
            ("late_orders", "5"),
            ("first_reply_minutes", ""),
            ("refund_rate_percent", "7.5"),
            ("reply_goal_minutes", "45"),
            ("ad_return_target", "3.5"),
        ]);
        let s = settings_from_form(&Settings::default(), &posted);
        assert_eq!(
            s.screens,
            vec![ScreenKind::SalesToday, ScreenKind::Response]
        );
        assert_eq!((s.handling_days, s.ship_cutoff.as_str()), (3, "15:30"));
        assert_eq!(s.wismo_tags, vec!["order-status", "parcel-chase"]);
        // Unticked boxes are simply absent from a form post.
        assert!(!s.quiet_hours && !s.thresholds.ad_return_below_target);
        assert_eq!(
            (s.quiet_start.as_str(), s.quiet_end.as_str()),
            ("21:00", "06:30")
        );
        assert_eq!(s.thresholds.late_orders, Some(5));
        assert_eq!(s.thresholds.first_reply_minutes, None);
        assert_eq!(s.thresholds.refund_rate_percent, Some(7.5));
        assert_eq!((s.reply_goal_minutes, s.ad_return_target), (45, 3.5));
        s.validate().unwrap();
    }

    #[test]
    fn an_empty_post_is_refused_by_validation_not_by_a_panic() {
        let s = settings_from_form(&Settings::default(), &[]);
        assert!(s.screens.is_empty());
        assert!(s.validate().is_err());
    }
}
