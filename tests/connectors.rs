//! The Meta, Google Ads and Shopify connectors against local mocks.
//!
//! Nothing here touches the network beyond 127.0.0.1. Each mock answers in
//! the shape the provider's documentation gives, and checks that the
//! connector asked the way the documentation says to.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use chrono::{NaiveDate, TimeZone, Utc};
use pulseboardserver::config::OAuthApp;
use pulseboardserver::data::ads::{AdAccount, AdNetwork, DaySpend};
use pulseboardserver::data::fixture::example_shop;
use pulseboardserver::data::google_ads::GoogleAds;
use pulseboardserver::data::meta::Meta;
use pulseboardserver::data::shopify::{Shopify, Tokens};
use pulseboardserver::metrics::TimeFrame;
use serde_json::{Value, json};

/// What the mocks saw, for the assertions.
type Seen = Arc<Mutex<Vec<String>>>;

async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

fn app() -> OAuthApp {
    OAuthApp {
        client_id: "app-id".into(),
        client_secret: "app-secret".into(),
    }
}

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

fn bearer(headers: &HeaderMap) -> String {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

// ---- Meta -------------------------------------------------------------------

async fn meta_mock(seen: Seen) -> String {
    let router = Router::new()
        .route(
            "/oauth/access_token",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                // First the code, then the long-lived exchange.
                if q.get("code").map(String::as_str) == Some("the-code") && q["client_secret"] == "app-secret" {
                    Json(json!({ "access_token": "short-token", "token_type": "bearer", "expires_in": 5000 }))
                } else if q.get("grant_type").map(String::as_str) == Some("fb_exchange_token")
                    && q["fb_exchange_token"] == "short-token"
                {
                    Json(json!({ "access_token": "long-token", "token_type": "bearer", "expires_in": 5184000 }))
                } else {
                    Json(json!({ "error": { "message": "bad request" } }))
                }
            }),
        )
        .route(
            "/me/adaccounts",
            get(|headers: HeaderMap| async move {
                assert_eq!(bearer(&headers), "Bearer long-token");
                Json(json!({ "data": [
                    { "account_id": "111", "name": "Tidebreak US", "currency": "USD", "timezone_name": "America/New_York", "id": "act_111" },
                    { "account_id": "222", "name": "Tidebreak EU", "currency": "EUR", "timezone_name": "Europe/Paris", "id": "act_222" },
                ], "paging": { "cursors": { "before": "a", "after": "b" } } }))
            }),
        )
        .route(
            "/{account}/insights",
            get(
                |State(seen): State<Seen>, Path(account): Path<String>, headers: HeaderMap, Query(q): Query<HashMap<String, String>>| async move {
                    assert_eq!(bearer(&headers), "Bearer long-token");
                    seen.lock().unwrap().push(format!("{account} {}", q.get("time_range").cloned().unwrap_or_default()));
                    if account != "act_111" {
                        return Json(json!({ "error": { "message": "Unsupported get request", "code": 100 } }));
                    }
                    assert_eq!((q["fields"].as_str(), q["time_increment"].as_str(), q["level"].as_str()), ("spend", "1", "account"));
                    Json(json!({ "data": [
                        { "account_id": "111", "date_start": "2026-12-07", "date_stop": "2026-12-07", "spend": "1590.00" },
                        { "account_id": "111", "date_start": "2026-12-08", "date_stop": "2026-12-08", "spend": "1530.5" },
                    ], "paging": { "cursors": { "before": "a", "after": "b" } } }))
                },
            ),
        )
        .with_state(seen);
    serve(router).await
}

#[tokio::test]
async fn meta_connects_and_reads_daily_spend() {
    let seen: Seen = Default::default();
    let base = meta_mock(seen.clone()).await;
    let meta = Meta::with_urls(
        reqwest::Client::new(),
        base.clone(),
        format!("{base}/dialog/oauth"),
    );

    let url = meta.authorize_url(
        &app(),
        "https://pulseboard.test/oauth/meta/callback",
        "state-1",
    );
    assert!(
        url.contains("client_id=app-id")
            && url.contains("scope=ads_read")
            && url.contains("state=state-1"),
        "{url}"
    );
    assert!(!url.contains("app-secret"));

    let token = meta
        .exchange_code(
            &app(),
            "https://pulseboard.test/oauth/meta/callback",
            "the-code",
        )
        .await
        .unwrap();
    assert_eq!(token, "long-token");

    let accounts = meta.ad_accounts(&token).await.unwrap();
    assert_eq!(accounts.len(), 2);
    assert_eq!(
        accounts[0],
        AdAccount {
            id: "111".into(),
            name: "Tidebreak US".into(),
            currency: "USD".into(),
            timezone: "America/New_York".into()
        }
    );

    // Only the account in the shop's currency is read.
    let detail = json!({ "accounts": accounts });
    let spend = meta
        .daily_spend(&example_shop(), &token, &detail, day(7), day(8))
        .await
        .unwrap();
    assert_eq!(
        spend,
        vec![
            DaySpend {
                day: day(7),
                cents: 159_000
            },
            DaySpend {
                day: day(8),
                cents: 153_050
            }
        ]
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0].starts_with("act_111 ")
            && seen[0].contains("2026-12-07")
            && seen[0].contains("2026-12-08"),
        "{seen:?}"
    );
}

#[tokio::test]
async fn meta_errors_name_the_problem_and_never_the_token() {
    let base = meta_mock(Default::default()).await;
    let meta = Meta::with_urls(
        reqwest::Client::new(),
        base.clone(),
        format!("{base}/dialog/oauth"),
    );
    // An error body must never be read as "no spend".
    let error = meta
        .account_spend("long-token", "999", day(7), day(8))
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("Unsupported get request"), "{error}");
    let error = meta
        .exchange_code(&app(), "https://x", "wrong-code")
        .await
        .unwrap_err()
        .to_string();
    assert!(
        !error.contains("app-secret") && !error.contains("long-token"),
        "{error}"
    );
}

// ---- Google Ads -------------------------------------------------------------

async fn google_mock(seen: Seen) -> String {
    let router = Router::new()
        .route(
            "/token",
            post(|Form(f): Form<HashMap<String, String>>| async move {
                assert_eq!((f["client_id"].as_str(), f["client_secret"].as_str()), ("app-id", "app-secret"));
                match f["grant_type"].as_str() {
                    "authorization_code" if f["code"] == "the-code" => {
                        Json(json!({ "access_token": "access-1", "expires_in": 3599, "refresh_token": "refresh-1", "token_type": "Bearer" }))
                    }
                    "refresh_token" if f["refresh_token"] == "refresh-1" => {
                        Json(json!({ "access_token": "access-2", "expires_in": 3599, "token_type": "Bearer" }))
                    }
                    _ => Json(json!({ "error": "invalid_grant", "error_description": "Bad Request" })),
                }
            }),
        )
        .route(
            "/customers:listAccessibleCustomers",
            get(|| async { Json(json!({ "resourceNames": ["customers/1234567890", "customers/5550001111"] })) }),
        )
        .route(
            "/customers/{id}/googleAds:searchStream",
            post(|State(seen): State<Seen>, Path(id): Path<String>, headers: HeaderMap, Json(body): Json<Value>| async move {
                assert!(bearer(&headers).starts_with("Bearer access-"));
                let query = body["query"].as_str().unwrap().to_string();
                seen.lock().unwrap().push(format!("{id}: {query}"));
                if query.contains("customer.manager") {
                    let manager = id == "5550001111";
                    return Json(json!([{ "results": [{ "customer": {
                        "resourceName": format!("customers/{id}"), "id": id, "descriptiveName": if manager { "Agency" } else { "Tidebreak" },
                        "currencyCode": "USD", "timeZone": "America/New_York", "manager": manager } }] }]));
                }
                // Two chunks, as a stream can send; costs are 64-bit, so text.
                Json(json!([
                    { "results": [{ "metrics": { "costMicros": "1060000000" }, "segments": { "date": "2026-12-07" } }] },
                    { "results": [{ "metrics": { "costMicros": "1020500000" }, "segments": { "date": "2026-12-08" } }] },
                ]))
            }),
        )
        .with_state(seen);
    serve(router).await
}

#[tokio::test]
async fn google_ads_connects_and_reads_daily_spend() {
    let seen: Seen = Default::default();
    let base = google_mock(seen.clone()).await;
    let google = GoogleAds::with_urls(
        reqwest::Client::new(),
        Some(app()),
        base.clone(),
        format!("{base}/auth"),
        format!("{base}/token"),
    );

    let url = google
        .authorize_url(
            "https://pulseboard.test/oauth/google_ads/callback",
            "state-2",
        )
        .unwrap();
    assert!(
        url.contains("access_type=offline")
            && url.contains("adwords")
            && url.contains("state=state-2"),
        "{url}"
    );

    let refresh = google
        .exchange_code(
            "https://pulseboard.test/oauth/google_ads/callback",
            "the-code",
        )
        .await
        .unwrap();
    assert_eq!(refresh, "refresh-1");
    let access = google.access_token(&refresh).await.unwrap();
    assert_eq!(access, "access-2");

    // The manager account is left out: it has no spend of its own.
    let accounts = google.ad_accounts(&access).await.unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        (accounts[0].id.as_str(), accounts[0].name.as_str()),
        ("1234567890", "Tidebreak")
    );

    let detail = json!({ "accounts": accounts });
    let spend = google
        .daily_spend(&example_shop(), &refresh, &detail, day(7), day(8))
        .await
        .unwrap();
    assert_eq!(
        spend,
        vec![
            DaySpend {
                day: day(7),
                cents: 106_000
            },
            DaySpend {
                day: day(8),
                cents: 102_050
            }
        ]
    );
    let last_query = seen.lock().unwrap().last().cloned().unwrap();
    assert!(
        last_query.contains("BETWEEN '2026-12-07' AND '2026-12-08'"),
        "{last_query}"
    );

    let error = google
        .exchange_code("https://x", "wrong")
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Bad Request") && !error.contains("app-secret"),
        "{error}"
    );
}

#[tokio::test]
async fn google_ads_without_an_oauth_app_says_what_is_missing() {
    let google = GoogleAds::new(reqwest::Client::new(), None);
    let error = google
        .authorize_url("https://x", "s")
        .unwrap_err()
        .to_string();
    assert!(error.contains("GOOGLE_ADS_CLIENT_ID"), "{error}");
}

// ---- Shopify ----------------------------------------------------------------

async fn shopify_mock(seen: Seen) -> String {
    let router = Router::new()
        .route(
            "/admin/oauth/access_token",
            post(|Form(f): Form<HashMap<String, String>>| async move {
                assert_eq!((f["client_id"].as_str(), f["client_secret"].as_str()), ("app-id", "app-secret"));
                if f.get("code").map(String::as_str) == Some("the-code") {
                    assert_eq!(f["expiring"], "1");
                    Json(json!({ "access_token": "shpat-1", "scope": "read_reports", "expires_in": 3600,
                                 "refresh_token": "shprt-1", "refresh_token_expires_in": 7776000 }))
                } else {
                    assert_eq!((f["grant_type"].as_str(), f["refresh_token"].as_str()), ("refresh_token", "shprt-1"));
                    Json(json!({ "access_token": "shpat-2", "scope": "read_reports", "expires_in": 3600,
                                 "refresh_token": "shprt-2", "refresh_token_expires_in": 7776000 }))
                }
            }),
        )
        .route(
            "/admin/api/2026-10/graphql.json",
            post(|State(seen): State<Seen>, headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers["x-shopify-access-token"], "shpat-1");
                let q = body["variables"]["q"].as_str().unwrap().to_string();
                seen.lock().unwrap().push(q.clone());
                if q.contains("total_sale ") {
                    return Json(json!({ "data": { "shopifyqlQuery": { "tableData": null,
                        "parseErrors": ["Column Not Found: Column 'total_sale' not found"] } } }));
                }
                let rows = if q.contains("GROUP BY referrer_source") {
                    json!([
                        { "referrer_source": "direct", "sessions": "610", "sessions_with_cart_additions": "60", "sessions_that_completed_checkout": "18" },
                        { "referrer_source": "search", "sessions": "520", "sessions_with_cart_additions": "50", "sessions_that_completed_checkout": "14" },
                        { "referrer_source": "social", "sessions": "430", "sessions_with_cart_additions": "32", "sessions_that_completed_checkout": "9" },
                        { "referrer_source": "email", "sessions": "240", "sessions_with_cart_additions": "20", "sessions_that_completed_checkout": "6" },
                        { "referrer_source": "unknown", "sessions": "160", "sessions_with_cart_additions": "10", "sessions_that_completed_checkout": "2" },
                    ])
                } else {
                    json!([{ "sessions": "1900", "sessions_that_completed_checkout": "44" }])
                };
                Json(json!({ "data": { "shopifyqlQuery": { "tableData": { "columns": [{ "name": "sessions", "dataType": "INTEGER" }], "rows": rows }, "parseErrors": [] } } }))
            }),
        )
        .with_state(seen);
    serve(router).await
}

#[tokio::test]
async fn shopify_connects_renews_and_reads_conversion() {
    let seen: Seen = Default::default();
    let base = shopify_mock(seen.clone()).await;
    let shopify = Shopify::with_base(reqwest::Client::new(), Some(app()), base);
    let shop = example_shop();
    let now = Utc.with_ymd_and_hms(2026, 12, 9, 19, 30, 0).unwrap();

    let tokens = shopify
        .exchange_code(&shop.domain, "the-code", now)
        .await
        .unwrap();
    assert_eq!(tokens.access_token, "shpat-1");
    assert_eq!(tokens.expires_at, Some(now + chrono::Duration::hours(1)));

    // Still good for an hour: nothing to renew. Nearly expired: renewed.
    assert_eq!(
        shopify
            .renew_if_needed(&shop.domain, &tokens, now)
            .await
            .unwrap(),
        None
    );
    let later = now + chrono::Duration::minutes(58);
    let renewed = shopify
        .renew_if_needed(&shop.domain, &tokens, later)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        renewed,
        Tokens {
            access_token: "shpat-2".into(),
            refresh_token: Some("shprt-2".into()),
            expires_at: Some(later + chrono::Duration::hours(1))
        }
    );

    // 14:30 on Wednesday 9 December in New York.
    let frame = TimeFrame::new(shop.timezone, now);
    let m = shopify
        .conversion(&shop, &tokens.access_token, &frame)
        .await
        .unwrap();
    assert_eq!((m.sessions, m.converted, m.added_to_cart), (1960, 49, 172));
    assert_eq!(
        (m.last_week_sessions, m.last_week_converted, m.weekday),
        (1900, 44, 2)
    );
    assert_eq!(m.channels[0], ("Direct".to_string(), 610));
    assert_eq!(m.channels.len(), 5);

    // The queries use the shop's own clock, not UTC.
    let seen = seen.lock().unwrap();
    assert!(
        seen[0].contains("SINCE 2026-12-09T00:00:00 UNTIL 2026-12-09T14:30:00"),
        "{}",
        seen[0]
    );
    assert!(
        seen[1].contains("SINCE 2026-12-02T00:00:00 UNTIL 2026-12-02T14:30:00"),
        "{}",
        seen[1]
    );
}

#[tokio::test]
async fn shopify_reports_a_query_it_cannot_read() {
    let base = shopify_mock(Default::default()).await;
    let shopify = Shopify::with_base(reqwest::Client::new(), Some(app()), base);
    let error = shopify
        .shopifyql(
            "tidebreak-outfitters.myshopify.com",
            "shpat-1",
            "FROM sales SHOW total_sale ",
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("Column Not Found"), "{error}");
    let error = shopify
        .shopifyql("not-a-shop.example.com", "shpat-1", "FROM sales SHOW x")
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("myshopify.com"), "{error}");
}
