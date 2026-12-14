//! Connecting a shop's Meta Ads, Google Ads or Shopify account from the
//! settings page.
//!
//! `connect` sends the owner to the provider with a one-time `state`. The
//! provider sends them back to `callback`, where the code is swapped for
//! tokens, which are stored encrypted. Read access only is asked for.

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use serde_json::json;

use super::settings::shop_for;
use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::{AppError, AppResult, Error, Result, invalid};
use crate::refresher;
use crate::state::AppState;

const PROVIDERS: [&str; 3] = ["meta", "google_ads", "shopify"];

fn redirect_uri(state: &AppState, provider: &str) -> String {
    format!("{}/oauth/{provider}/callback", state.config.public_url)
}

/// `GET /s/<link>/connect/<provider>`
pub async fn connect(
    State(state): State<AppState>,
    Path((link, provider)): Path<(String, String)>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err(AppError::NotFound);
    }
    if state.config.master_key.is_none() {
        return Err(AppError::BadRequest(
            "accounts cannot be connected until PULSEBOARD_MASTER_KEY is set".into(),
        ));
    }
    let oauth_state = store::create_oauth_state(&state.db, shop.id, &provider, &link).await?;
    let redirect = redirect_uri(&state, &provider);
    let url = match provider.as_str() {
        "meta" => {
            let app = state
                .config
                .meta
                .as_ref()
                .ok_or_else(|| invalid("Meta Ads is not set up on this server"))?;
            state.meta.authorize_url(app, &redirect, &oauth_state)
        }
        "google_ads" => state.google.authorize_url(&redirect, &oauth_state)?,
        _ => state
            .shopify
            .authorize_url(&shop.domain, &redirect, &oauth_state)?,
    };
    Ok(Redirect::to(&url).into_response())
}

/// Swap the code for tokens and store them. Returns nothing secret.
async fn finish(
    state: &AppState,
    shop: &Shop,
    provider: &str,
    code: &str,
    params: &[(String, String)],
) -> Result<()> {
    let key = state
        .config
        .master_key
        .as_ref()
        .ok_or_else(|| Error::Crypto("PULSEBOARD_MASTER_KEY is not set".into()))?;
    let redirect = redirect_uri(state, provider);
    match provider {
        "meta" => {
            let app = state
                .config
                .meta
                .as_ref()
                .ok_or_else(|| invalid("Meta Ads is not set up on this server"))?;
            let token = state.meta.exchange_code(app, &redirect, code).await?;
            let accounts = state.meta.ad_accounts(&token).await?;
            store::put_credential(
                &state.db,
                key,
                shop.id,
                "meta",
                &token,
                &json!({ "accounts": accounts }),
            )
            .await
        }
        "google_ads" => {
            let refresh_token = state.google.exchange_code(&redirect, code).await?;
            let access_token = state.google.access_token(&refresh_token).await?;
            let accounts = state.google.ad_accounts(&access_token).await?;
            store::put_credential(
                &state.db,
                key,
                shop.id,
                "google_ads",
                &refresh_token,
                &json!({ "accounts": accounts }),
            )
            .await
        }
        _ => {
            // Shopify signs its callback, and names the shop it is for.
            let named = params
                .iter()
                .find(|(k, _)| k == "shop")
                .map(|(_, v)| v.as_str());
            if !state.shopify.callback_is_genuine(params) || named != Some(shop.domain.as_str()) {
                return Err(invalid("the Shopify callback did not check out"));
            }
            let tokens = state
                .shopify
                .exchange_code(&shop.domain, code, state.clock.now())
                .await?;
            store::put_credential(
                &state.db,
                key,
                shop.id,
                "shopify",
                &serde_json::to_string(&tokens)?,
                &json!({ "shop": shop.domain }),
            )
            .await
        }
    }
}

/// `GET /oauth/<provider>/callback`
pub async fn callback(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    Query(params): Query<Vec<(String, String)>>,
) -> AppResult<Response> {
    let get = |name: &str| {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    // The state ties this visit to a shop. Without a good one there is
    // nowhere to send the visitor back to.
    let oauth_state = get("state").ok_or(AppError::NotFound)?;
    let (shop_id, link) =
        store::take_oauth_state(&state.db, oauth_state, &provider, state.clock.now())
            .await?
            .ok_or(AppError::NotFound)?;
    let shop = shops::by_id(&state.db, shop_id)
        .await?
        .ok_or(AppError::NotFound)?;

    let outcome = match get("code") {
        Some(code) => finish(&state, &shop, &provider, code, &params).await,
        // The owner pressed Cancel, or the provider refused.
        None => Err(invalid("the provider sent no code")),
    };
    match outcome {
        Ok(()) => {
            tracing::info!(shop = %shop.domain, provider, "account connected");
            refresher::refresh_shop(&state, &shop, false).await;
            Ok(Redirect::to(&format!("/s/{link}?connected={provider}")).into_response())
        }
        Err(error) => {
            tracing::warn!(shop = %shop.domain, provider, %error, "connecting an account failed");
            Ok(Redirect::to(&format!("/s/{link}?error={provider}")).into_response())
        }
    }
}

/// `POST /s/<link>/disconnect/<provider>`
pub async fn disconnect(
    State(state): State<AppState>,
    Path((link, provider)): Path<(String, String)>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    if !PROVIDERS.contains(&provider.as_str()) {
        return Err(AppError::NotFound);
    }
    store::delete_credential(&state.db, shop.id, &provider).await?;
    tracing::info!(shop = %shop.domain, provider, "account disconnected");
    refresher::refresh_shop(&state, &shop, false).await;
    Ok(Redirect::to(&format!("/s/{link}?disconnected={provider}")).into_response())
}
