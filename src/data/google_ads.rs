//! Google Ads API: daily ad spend, and the OAuth hand-off that connects an
//! account. Everything about Google's wire format is in this file.
//!
//! Google Ads API v26 (October 2026), over REST. Google retired developer
//! tokens in September 2026: access now depends on the access level of the
//! Cloud project the OAuth client belongs to (see DEPLOY.md).

use chrono::NaiveDate;
use serde::Deserialize;

use super::ads::{AdAccount, AdNetwork, DaySpend, accounts, sum_by_day, usable};
use super::warehouse::BoxFuture;
use crate::config::OAuthApp;
use crate::db::shops::Shop;
use crate::error::{Error, Result};

pub const API_VERSION: &str = "v26";
const SCOPE: &str = "https://www.googleapis.com/auth/adwords";

#[derive(Clone)]
pub struct GoogleAds {
    http: reqwest::Client,
    /// `https://googleads.googleapis.com/v26`. Tests point this at a mock.
    api_url: String,
    auth_url: String,
    token_url: String,
    /// The OAuth app, needed again every hour to renew the access token.
    app: Option<OAuthApp>,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessible {
    #[serde(default)]
    resource_names: Vec<String>,
}

/// One chunk of a `searchStream` answer.
#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    results: Vec<serde_json::Value>,
}

impl GoogleAds {
    pub fn new(http: reqwest::Client, app: Option<OAuthApp>) -> Self {
        Self::with_urls(
            http,
            app,
            format!("https://googleads.googleapis.com/{API_VERSION}"),
            "https://accounts.google.com/o/oauth2/v2/auth".into(),
            "https://oauth2.googleapis.com/token".into(),
        )
    }

    pub fn with_urls(
        http: reqwest::Client,
        app: Option<OAuthApp>,
        api_url: String,
        auth_url: String,
        token_url: String,
    ) -> Self {
        Self {
            http,
            api_url,
            auth_url,
            token_url,
            app,
        }
    }

    fn app(&self) -> Result<&OAuthApp> {
        self.app
            .as_ref()
            .ok_or_else(|| Error::Invalid("Google Ads is not set up: GOOGLE_ADS_CLIENT_ID and GOOGLE_ADS_CLIENT_SECRET are missing".into()))
    }

    /// Where to send the owner to approve access. `access_type=offline` and
    /// `prompt=consent` make Google hand back a refresh token.
    pub fn authorize_url(&self, redirect_uri: &str, state: &str) -> Result<String> {
        let mut url = reqwest::Url::parse(&self.auth_url).expect("valid auth URL");
        url.query_pairs_mut()
            .append_pair("client_id", &self.app()?.client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", SCOPE)
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent")
            .append_pair("state", state);
        Ok(url.into())
    }

    /// Swap the code from the callback for a refresh token, which is what
    /// gets stored.
    pub async fn exchange_code(&self, redirect_uri: &str, code: &str) -> Result<String> {
        let app = self.app()?;
        let reply: TokenReply = self
            .send(self.http.post(&self.token_url).form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("client_id", app.client_id.as_str()),
                ("client_secret", app.client_secret.as_str()),
                ("redirect_uri", redirect_uri),
            ]))
            .await?;
        reply
            .refresh_token
            .ok_or_else(|| Error::Upstream("Google did not send a refresh token. Remove the app's access in the Google account and connect again.".into()))
    }

    /// A fresh access token. They last about an hour.
    pub async fn access_token(&self, refresh_token: &str) -> Result<String> {
        let app = self.app()?;
        let reply: TokenReply = self
            .send(self.http.post(&self.token_url).form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", app.client_id.as_str()),
                ("client_secret", app.client_secret.as_str()),
            ]))
            .await?;
        Ok(reply.access_token)
    }

    /// The accounts the owner can reach that actually run ads: manager
    /// accounts are left out, since they hold no spend of their own.
    pub async fn ad_accounts(&self, access_token: &str) -> Result<Vec<AdAccount>> {
        let url = format!("{}/customers:listAccessibleCustomers", self.api_url);
        let listed: Accessible = self
            .send(self.http.get(&url).bearer_auth(access_token))
            .await?;
        let mut out = Vec::new();
        for name in listed.resource_names {
            let id = name.trim_start_matches("customers/").to_string();
            let query = "SELECT customer.id, customer.descriptive_name, customer.currency_code, customer.time_zone, customer.manager FROM customer";
            // An account the owner can see but not query (closed, say) is skipped.
            let Ok(rows) = self.search(access_token, &id, query).await else {
                continue;
            };
            for row in rows {
                let customer = &row["customer"];
                if customer["manager"].as_bool().unwrap_or(false) {
                    continue;
                }
                out.push(AdAccount {
                    id: id.clone(),
                    name: customer["descriptiveName"]
                        .as_str()
                        .unwrap_or(&id)
                        .to_string(),
                    currency: customer["currencyCode"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    timezone: customer["timeZone"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }
        Ok(out)
    }

    /// Spend per day for one account, both dates included, in the account's
    /// own currency and time zone.
    pub async fn account_spend(
        &self,
        access_token: &str,
        customer_id: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DaySpend>> {
        let query = format!(
            "SELECT segments.date, metrics.cost_micros FROM customer WHERE segments.date BETWEEN '{from}' AND '{to}'"
        );
        let mut out = Vec::new();
        for row in self.search(access_token, customer_id, &query).await? {
            let date = row["segments"]["date"].as_str().unwrap_or_default();
            let day = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| {
                Error::Upstream(format!("Google sent a date it should not: {date}"))
            })?;
            // 64-bit numbers arrive as text in JSON.
            let micros = match &row["metrics"]["costMicros"] {
                serde_json::Value::String(s) => s.parse::<i64>().unwrap_or(0),
                other => other.as_i64().unwrap_or(0),
            };
            // A micro is a millionth of the currency unit; a cent is 10,000.
            out.push(DaySpend {
                day,
                cents: (micros as f64 / 10_000.0).round() as i64,
            });
        }
        Ok(out)
    }

    async fn search(
        &self,
        access_token: &str,
        customer_id: &str,
        query: &str,
    ) -> Result<Vec<serde_json::Value>> {
        let id: String = customer_id.chars().filter(|c| c.is_ascii_digit()).collect();
        let url = format!("{}/customers/{id}/googleAds:searchStream", self.api_url);
        let chunks: Vec<Chunk> = self
            .send(
                self.http
                    .post(&url)
                    .bearer_auth(access_token)
                    .json(&serde_json::json!({ "query": query })),
            )
            .await?;
        Ok(chunks.into_iter().flat_map(|c| c.results).collect())
    }

    async fn send<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T> {
        let response = request.send().await?;
        let status = response.status();
        let body = response.text().await?;
        let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        // The token endpoint and the Ads API word their errors differently.
        let failed =
            parsed.get("error").is_some() || parsed.get(0).and_then(|c| c.get("error")).is_some();
        if !status.is_success() || failed {
            let message = parsed["error_description"]
                .as_str()
                .or_else(|| parsed["error"]["message"].as_str())
                .or_else(|| parsed[0]["error"]["message"].as_str())
                .unwrap_or("no detail");
            return Err(Error::Upstream(format!(
                "Google answered {status}: {message}"
            )));
        }
        serde_json::from_value(parsed)
            .map_err(|e| Error::Upstream(format!("Google sent something unexpected: {e}")))
    }
}

impl AdNetwork for GoogleAds {
    fn key(&self) -> &'static str {
        "google_ads"
    }

    /// `secret` is the stored refresh token.
    fn daily_spend<'a>(
        &'a self,
        shop: &'a Shop,
        secret: &'a str,
        detail: &'a serde_json::Value,
        from: NaiveDate,
        to: NaiveDate,
    ) -> BoxFuture<'a, Result<Vec<DaySpend>>> {
        Box::pin(async move {
            let all = accounts(detail);
            let usable = usable(&all, shop);
            if usable.is_empty() {
                return Ok(Vec::new());
            }
            let access = self.access_token(secret).await?;
            let mut rows = Vec::new();
            for account in usable {
                rows.extend(self.account_spend(&access, &account.id, from, to).await?);
            }
            Ok(sum_by_day(rows))
        })
    }
}
