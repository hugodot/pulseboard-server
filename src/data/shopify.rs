//! Shopify, directly: store sessions and conversion from ShopifyQL, and the
//! OAuth hand-off that connects a shop. Everything about Shopify's wire
//! format is in this file.
//!
//! Admin GraphQL API 2026-10, `shopifyqlQuery`. It needs the `read_reports`
//! scope, and Shopify's approval for protected customer data (level 2).

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::OAuthApp;
use crate::crypto::{constant_time_eq, hmac_sha256, to_hex};
use crate::db::shops::Shop;
use crate::error::{Error, Result};
use crate::metrics::{Conversion, TimeFrame};

pub const API_VERSION: &str = "2026-10";
const SCOPE: &str = "read_reports";

/// What is stored (encrypted) for a connected shop. Shopify's offline tokens
/// expire and are renewed with the refresh token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Clone)]
pub struct Shopify {
    http: reqwest::Client,
    app: Option<OAuthApp>,
    /// Tests send every shop's calls to one mock instead of
    /// `https://<shop domain>`.
    base_override: Option<String>,
}

/// `^[a-zA-Z0-9][a-zA-Z0-9-]*\.myshopify\.com$`, as Shopify asks callers to check.
pub fn is_shop_domain(domain: &str) -> bool {
    match domain.strip_suffix(".myshopify.com") {
        Some(name) => {
            !name.is_empty()
                && name.as_bytes()[0].is_ascii_alphanumeric()
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }
        None => false,
    }
}

impl Shopify {
    pub fn new(http: reqwest::Client, app: Option<OAuthApp>) -> Self {
        Self {
            http,
            app,
            base_override: None,
        }
    }

    pub fn with_base(http: reqwest::Client, app: Option<OAuthApp>, base: String) -> Self {
        Self {
            http,
            app,
            base_override: Some(base),
        }
    }

    fn app(&self) -> Result<&OAuthApp> {
        self.app.as_ref().ok_or_else(|| {
            Error::Invalid(
                "Shopify is not set up: SHOPIFY_API_KEY and SHOPIFY_API_SECRET are missing".into(),
            )
        })
    }

    fn base(&self, shop_domain: &str) -> Result<String> {
        if !is_shop_domain(shop_domain) {
            return Err(Error::Invalid(format!(
                "{shop_domain} is not a myshopify.com domain"
            )));
        }
        Ok(self
            .base_override
            .clone()
            .unwrap_or_else(|| format!("https://{shop_domain}")))
    }

    /// Where to send the owner to approve read access to their reports.
    pub fn authorize_url(
        &self,
        shop_domain: &str,
        redirect_uri: &str,
        state: &str,
    ) -> Result<String> {
        if !is_shop_domain(shop_domain) {
            return Err(Error::Invalid(format!(
                "{shop_domain} is not a myshopify.com domain"
            )));
        }
        let mut url = reqwest::Url::parse(&format!("https://{shop_domain}/admin/oauth/authorize"))
            .expect("valid URL");
        url.query_pairs_mut()
            .append_pair("client_id", &self.app()?.client_id)
            .append_pair("scope", SCOPE)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("state", state);
        Ok(url.into())
    }

    /// Check the callback's `hmac`: every other parameter, sorted by name,
    /// joined as `name=value&...`, signed with the app's secret.
    pub fn callback_is_genuine(&self, params: &[(String, String)]) -> bool {
        let Ok(app) = self.app() else { return false };
        let Some(given) = params
            .iter()
            .find(|(k, _)| k == "hmac")
            .map(|(_, v)| v.as_str())
        else {
            return false;
        };
        let mut rest: Vec<&(String, String)> = params.iter().filter(|(k, _)| k != "hmac").collect();
        rest.sort();
        let message = rest
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let expected = to_hex(&hmac_sha256(
            app.client_secret.as_bytes(),
            message.as_bytes(),
        ));
        constant_time_eq(&expected, &given.to_ascii_lowercase())
    }

    /// Swap the code from the callback for tokens.
    pub async fn exchange_code(
        &self,
        shop_domain: &str,
        code: &str,
        now: DateTime<Utc>,
    ) -> Result<Tokens> {
        let app = self.app()?;
        self.token_request(
            shop_domain,
            &[
                ("client_id", app.client_id.as_str()),
                ("client_secret", app.client_secret.as_str()),
                ("code", code),
                // New apps must ask for expiring offline tokens.
                ("expiring", "1"),
            ],
            now,
        )
        .await
    }

    /// Renew tokens that are about to expire. `None` if they are still good.
    pub async fn renew_if_needed(
        &self,
        shop_domain: &str,
        tokens: &Tokens,
        now: DateTime<Utc>,
    ) -> Result<Option<Tokens>> {
        let (Some(expires_at), Some(refresh_token)) =
            (tokens.expires_at, tokens.refresh_token.as_deref())
        else {
            return Ok(None);
        };
        if expires_at - now > Duration::minutes(5) {
            return Ok(None);
        }
        let app = self.app()?;
        let renewed = self
            .token_request(
                shop_domain,
                &[
                    ("client_id", app.client_id.as_str()),
                    ("client_secret", app.client_secret.as_str()),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", refresh_token),
                ],
                now,
            )
            .await?;
        Ok(Some(renewed))
    }

    async fn token_request(
        &self,
        shop_domain: &str,
        form: &[(&str, &str)],
        now: DateTime<Utc>,
    ) -> Result<Tokens> {
        let url = format!("{}/admin/oauth/access_token", self.base(shop_domain)?);
        let response = self.http.post(&url).form(form).send().await?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            return Err(Error::Upstream(format!(
                "Shopify answered {status} to the token request"
            )));
        }
        let reply: TokenReply = serde_json::from_str(&body)
            .map_err(|e| Error::Upstream(format!("Shopify sent something unexpected: {e}")))?;
        Ok(Tokens {
            access_token: reply.access_token,
            refresh_token: reply.refresh_token,
            expires_at: reply.expires_in.map(|secs| now + Duration::seconds(secs)),
        })
    }

    /// Run one ShopifyQL query. Each row maps column name to its text value.
    pub async fn shopifyql(
        &self,
        shop_domain: &str,
        access_token: &str,
        query: &str,
    ) -> Result<Vec<HashMap<String, String>>> {
        let url = format!(
            "{}/admin/api/{API_VERSION}/graphql.json",
            self.base(shop_domain)?
        );
        let body = serde_json::json!({
            "query": "query Q($q: String!) { shopifyqlQuery(query: $q) { tableData { columns { name dataType } rows } parseErrors } }",
            "variables": { "q": query },
        });
        let response = self
            .http
            .post(&url)
            .header("X-Shopify-Access-Token", access_token)
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(Error::Upstream(format!("Shopify answered {status}")));
        }
        let reply: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| Error::Upstream(format!("Shopify sent something unexpected: {e}")))?;
        if let Some(message) = reply["errors"][0]["message"].as_str() {
            return Err(Error::Upstream(format!(
                "Shopify refused the query: {message}"
            )));
        }
        let result = &reply["data"]["shopifyqlQuery"];
        if let Some(message) = result["parseErrors"][0].as_str() {
            return Err(Error::Upstream(format!(
                "Shopify could not read the query: {message}"
            )));
        }
        let rows = result["tableData"]["rows"]
            .as_array()
            .ok_or_else(|| Error::Upstream("Shopify sent no table".into()))?;
        Ok(rows
            .iter()
            .filter_map(|row| row.as_object())
            .map(|row| {
                row.iter()
                    .map(|(k, v)| {
                        (
                            k.clone(),
                            v.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string()),
                        )
                    })
                    .collect()
            })
            .collect())
    }

    /// Screen 12's numbers: today so far by where visits came from, and the
    /// same weekday last week to the same time. Times are written as the
    /// shop's local clock, which is how Shopify's reports read them.
    pub async fn conversion(
        &self,
        shop: &Shop,
        access_token: &str,
        f: &TimeFrame,
    ) -> Result<Conversion> {
        let local = |t: DateTime<Utc>| {
            t.with_timezone(&shop.timezone)
                .format("%Y-%m-%dT%H:%M:%S")
                .to_string()
        };
        let today = format!(
            "FROM sessions SHOW sessions, sessions_with_cart_additions, sessions_that_completed_checkout \
             WHERE human_or_bot_session = 'human' GROUP BY referrer_source \
             SINCE {} UNTIL {} ORDER BY sessions DESC",
            local(f.today_start()),
            local(f.now),
        );
        let last_week = format!(
            "FROM sessions SHOW sessions, sessions_that_completed_checkout \
             WHERE human_or_bot_session = 'human' SINCE {} UNTIL {}",
            local(f.day_start(-7)),
            local(f.same_time_days_ago(7)),
        );
        let number = |row: &HashMap<String, String>, column: &str| -> u32 {
            row.get(column)
                .and_then(|v| v.parse::<f64>().ok())
                .map(|v| v.round() as u32)
                .unwrap_or(0)
        };

        let mut m = Conversion {
            sessions: 0,
            converted: 0,
            last_week_sessions: 0,
            last_week_converted: 0,
            added_to_cart: 0,
            channels: Vec::new(),
            weekday: f.weekday(),
        };
        for row in self.shopifyql(&shop.domain, access_token, &today).await? {
            let sessions = number(&row, "sessions");
            m.sessions += sessions;
            m.added_to_cart += number(&row, "sessions_with_cart_additions");
            m.converted += number(&row, "sessions_that_completed_checkout");
            let source = row
                .get("referrer_source")
                .map(String::as_str)
                .unwrap_or("unknown");
            m.channels
                .push((crate::metrics::topics::tag_label(source), sessions));
        }
        m.channels.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for row in self
            .shopifyql(&shop.domain, access_token, &last_week)
            .await?
        {
            m.last_week_sessions += number(&row, "sessions");
            m.last_week_converted += number(&row, "sessions_that_completed_checkout");
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Shopify {
        let app = OAuthApp {
            client_id: "key".into(),
            client_secret: "hush".into(),
        };
        Shopify::new(reqwest::Client::new(), Some(app))
    }

    #[test]
    fn only_myshopify_domains_are_accepted() {
        assert!(is_shop_domain("tidebreak-outfitters.myshopify.com"));
        assert!(!is_shop_domain("tidebreak.example.com"));
        assert!(!is_shop_domain(".myshopify.com"));
        assert!(!is_shop_domain("-bad.myshopify.com"));
        assert!(!is_shop_domain("evil.com/x.myshopify.com"));
    }

    #[test]
    fn the_authorize_url_asks_for_reports_only() {
        let url = client()
            .authorize_url(
                "a.myshopify.com",
                "https://pulseboard.test/oauth/shopify/callback",
                "xyz",
            )
            .unwrap();
        assert!(url.starts_with(
            "https://a.myshopify.com/admin/oauth/authorize?client_id=key&scope=read_reports&"
        ));
        assert!(url.ends_with("&state=xyz"));
        assert!(
            client()
                .authorize_url("evil.com", "https://x", "s")
                .is_err()
        );
    }

    #[test]
    fn the_callback_signature_is_checked() {
        let c = client();
        let mut params: Vec<(String, String)> = [
            ("shop", "a.myshopify.com"),
            ("code", "abc"),
            ("state", "xyz"),
            ("timestamp", "1"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let message = "code=abc&shop=a.myshopify.com&state=xyz&timestamp=1";
        let good = to_hex(&hmac_sha256(b"hush", message.as_bytes()));
        params.push(("hmac".into(), good));
        assert!(c.callback_is_genuine(&params));
        params[1].1 = "tampered".into();
        assert!(!c.callback_is_genuine(&params));
        assert!(!c.callback_is_genuine(&params[..4]));
    }
}
