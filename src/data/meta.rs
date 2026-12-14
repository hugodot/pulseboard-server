//! Meta Marketing API: daily ad spend, and the OAuth hand-off that connects
//! an ad account. Everything about Meta's wire format is in this file.
//!
//! Marketing API v27.0 (November 2026). The token is sent as a bearer
//! header, never in a URL, so it cannot end up in a log.

use chrono::NaiveDate;
use serde::Deserialize;

use super::ads::{
    AdAccount, AdNetwork, DaySpend, accounts, parse_amount_cents, sum_by_day, usable,
};
use super::warehouse::BoxFuture;
use crate::config::OAuthApp;
use crate::db::shops::Shop;
use crate::error::{Error, Result};

pub const API_VERSION: &str = "v27.0";

#[derive(Clone)]
pub struct Meta {
    http: reqwest::Client,
    /// `https://graph.facebook.com/v27.0`. Tests point this at a mock.
    graph_url: String,
    /// `https://www.facebook.com/v27.0/dialog/oauth`.
    dialog_url: String,
}

#[derive(Deserialize)]
struct Page<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
    #[serde(default)]
    paging: Option<Paging>,
}

#[derive(Deserialize)]
struct Paging {
    next: Option<String>,
}

#[derive(Deserialize)]
struct InsightRow {
    spend: Option<String>,
    date_start: String,
}

#[derive(Deserialize)]
struct AccountRow {
    account_id: String,
    name: Option<String>,
    currency: Option<String>,
    timezone_name: Option<String>,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
}

impl Meta {
    pub fn new(http: reqwest::Client) -> Self {
        Self::with_urls(
            http,
            format!("https://graph.facebook.com/{API_VERSION}"),
            format!("https://www.facebook.com/{API_VERSION}/dialog/oauth"),
        )
    }

    pub fn with_urls(http: reqwest::Client, graph_url: String, dialog_url: String) -> Self {
        Self {
            http,
            graph_url,
            dialog_url,
        }
    }

    /// Where to send the owner to approve read access to their ad accounts.
    pub fn authorize_url(&self, app: &OAuthApp, redirect_uri: &str, state: &str) -> String {
        let mut url = reqwest::Url::parse(&self.dialog_url).expect("valid dialog URL");
        url.query_pairs_mut()
            .append_pair("client_id", &app.client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("state", state)
            .append_pair("scope", "ads_read");
        url.into()
    }

    /// Swap the code from the callback for a long-lived access token.
    pub async fn exchange_code(
        &self,
        app: &OAuthApp,
        redirect_uri: &str,
        code: &str,
    ) -> Result<String> {
        let url = format!("{}/oauth/access_token", self.graph_url);
        let short: TokenReply = self
            .get_json(self.http.get(&url).query(&[
                ("client_id", app.client_id.as_str()),
                ("redirect_uri", redirect_uri),
                ("client_secret", app.client_secret.as_str()),
                ("code", code),
            ]))
            .await?;
        // The first token lasts hours. Trade it for the long-lived kind.
        let long: TokenReply = self
            .get_json(self.http.get(&url).query(&[
                ("grant_type", "fb_exchange_token"),
                ("client_id", app.client_id.as_str()),
                ("client_secret", app.client_secret.as_str()),
                ("fb_exchange_token", short.access_token.as_str()),
            ]))
            .await?;
        Ok(long.access_token)
    }

    /// The ad accounts the token can read.
    pub async fn ad_accounts(&self, token: &str) -> Result<Vec<AdAccount>> {
        let url = format!("{}/me/adaccounts", self.graph_url);
        let mut request = self.http.get(&url).query(&[
            ("fields", "account_id,name,currency,timezone_name"),
            ("limit", "200"),
        ]);
        let mut out = Vec::new();
        loop {
            let page: Page<AccountRow> = self.get_json(request.bearer_auth(token)).await?;
            out.extend(page.data.into_iter().map(|a| AdAccount {
                name: a.name.unwrap_or_else(|| a.account_id.clone()),
                id: a.account_id,
                currency: a.currency.unwrap_or_default(),
                timezone: a.timezone_name.unwrap_or_default(),
            }));
            match page.paging.and_then(|p| p.next) {
                Some(next) => request = self.http.get(self.same_host(&next)?),
                None => return Ok(out),
            }
        }
    }

    /// Spend per day for one ad account, both dates included. Meta reports
    /// in the ad account's own time zone and currency.
    pub async fn account_spend(
        &self,
        token: &str,
        account_id: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DaySpend>> {
        let url = format!(
            "{}/act_{}/insights",
            self.graph_url,
            account_id.trim_start_matches("act_")
        );
        let range =
            serde_json::json!({ "since": from.to_string(), "until": to.to_string() }).to_string();
        let mut request = self.http.get(&url).query(&[
            ("fields", "spend"),
            ("level", "account"),
            ("time_increment", "1"),
            ("time_range", range.as_str()),
            ("limit", "100"),
        ]);
        let mut out = Vec::new();
        loop {
            let page: Page<InsightRow> = self.get_json(request.bearer_auth(token)).await?;
            for row in page.data {
                let day = NaiveDate::parse_from_str(&row.date_start, "%Y-%m-%d").map_err(|_| {
                    Error::Upstream(format!(
                        "Meta sent a date it should not: {}",
                        row.date_start
                    ))
                })?;
                let cents = row
                    .spend
                    .as_deref()
                    .and_then(parse_amount_cents)
                    .unwrap_or(0);
                out.push(DaySpend { day, cents });
            }
            match page.paging.and_then(|p| p.next) {
                Some(next) => request = self.http.get(self.same_host(&next)?),
                None => return Ok(out),
            }
        }
    }

    /// A "next page" link is only followed if it stays on the API's host.
    fn same_host(&self, next: &str) -> Result<reqwest::Url> {
        let next = reqwest::Url::parse(next)
            .map_err(|_| Error::Upstream("Meta sent a bad paging link".into()))?;
        let ours = reqwest::Url::parse(&self.graph_url).expect("valid graph URL");
        if next.host_str() == ours.host_str() && next.scheme() == ours.scheme() {
            Ok(next)
        } else {
            Err(Error::Upstream(
                "Meta's paging link points somewhere else".into(),
            ))
        }
    }

    async fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T> {
        let response = request.send().await?;
        let status = response.status();
        let body = response.text().await?;
        let parsed: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        // Meta's error body names the problem and holds no secret. It can
        // arrive with any status.
        if !status.is_success() || parsed.get("error").is_some() {
            let message = parsed["error"]["message"].as_str().unwrap_or("no detail");
            return Err(Error::Upstream(format!(
                "Meta answered {status}: {message}"
            )));
        }
        serde_json::from_value(parsed)
            .map_err(|e| Error::Upstream(format!("Meta sent something unexpected: {e}")))
    }
}

impl AdNetwork for Meta {
    fn key(&self) -> &'static str {
        "meta"
    }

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
            let mut rows = Vec::new();
            for account in usable(&all, shop) {
                rows.extend(self.account_spend(secret, &account.id, from, to).await?);
            }
            Ok(sum_by_day(rows))
        })
    }
}
