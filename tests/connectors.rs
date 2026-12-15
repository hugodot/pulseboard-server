//! The Shopify connector against a local mock.
//!
//! Nothing here touches the network beyond 127.0.0.1. The mock answers in
//! the shape Shopify's documentation gives, and checks that the connector
//! asked the way the documentation says to.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Form, Json, Router};
use chrono::{TimeZone, Utc};
use pulseboardserver::config::OAuthApp;
use pulseboardserver::data::fixture::example_shop;
use pulseboardserver::data::shopify::{Shopify, Tokens};
use pulseboardserver::metrics::TimeFrame;
use serde_json::{Value, json};

// What the mocks saw, for the assertions.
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

// ---- Shopify ----------------------------------------------------------------

async fn shopify_mock(seen: Seen) -> String {
    let router = Router::new()
        .route(
            "/admin/oauth/access_token",
            post(|Form(f): Form<HashMap<String, String>>| async move {
                assert_eq!(
                    (f["client_id"].as_str(), f["client_secret"].as_str()),
                    ("app-id", "app-secret")
                );
                if f.get("code").map(String::as_str) == Some("the-code") {
                    assert_eq!(f["expiring"], "1");
                    Json(
                        json!({ "access_token": "shpat-1", "scope": "read_reports", "expires_in": 3600,
                                 "refresh_token": "shprt-1", "refresh_token_expires_in": 7776000 }),
                    )
                } else {
                    assert_eq!(
                        (f["grant_type"].as_str(), f["refresh_token"].as_str()),
                        ("refresh_token", "shprt-1")
                    );
                    Json(
                        json!({ "access_token": "shpat-2", "scope": "read_reports", "expires_in": 3600,
                                 "refresh_token": "shprt-2", "refresh_token_expires_in": 7776000 }),
                    )
                }
            }),
        )
        .route(
            "/admin/api/2026-10/graphql.json",
            post(
                |State(seen): State<Seen>, headers: HeaderMap, Json(body): Json<Value>| async move {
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
                },
            ),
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
