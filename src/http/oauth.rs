//! Connecting a shop's Shopify account from the settings page, for the
//! Conversion screen.
//!
//! `connect` sends the owner to Shopify with a one-time `state`. Shopify
//! sends them back to `callback`, where the code is swapped for tokens,
//! which are stored encrypted. Read access to reports is all that is asked
//! for.
//!
//! The address carries the provider's name so another could be added, but
//! Shopify is the only one.

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use serde_json::json;

use super::settings::shop_for;
use crate::db::shops::{self, Shop};
use crate::db::store;
use crate::error::{AppError, AppResult, Error, Result, invalid};
use crate::refresher;
use crate::state::AppState;

pub const SHOPIFY: &str = "shopify";

fn redirect_uri(state: &AppState) -> String {
    format!("{}/oauth/{SHOPIFY}/callback", state.config.public_url)
}

/// `GET /s/<link>/connect/shopify`
pub async fn connect(
    State(state): State<AppState>,
    Path((link, provider)): Path<(String, String)>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    if provider != SHOPIFY {
        return Err(AppError::NotFound);
    }
    if state.config.master_key.is_none() {
        return Err(AppError::BadRequest(
            "accounts cannot be connected until PULSEBOARD_MASTER_KEY is set".into(),
        ));
    }
    let oauth_state = store::create_oauth_state(&state.db, shop.id, SHOPIFY, &link).await?;
    let url = state
        .shopify
        .authorize_url(&shop.domain, &redirect_uri(&state), &oauth_state)?;
    Ok(Redirect::to(&url).into_response())
}

/// Swap the code for tokens and store them. Returns nothing secret.
async fn finish(
    state: &AppState,
    shop: &Shop,
    code: &str,
    params: &[(String, String)],
) -> Result<()> {
    let key = state
        .config
        .master_key
        .as_ref()
        .ok_or_else(|| Error::Crypto("PULSEBOARD_MASTER_KEY is not set".into()))?;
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
        SHOPIFY,
        &serde_json::to_string(&tokens)?,
        &json!({ "shop": shop.domain }),
    )
    .await
}

/// `GET /oauth/shopify/callback`
pub async fn callback(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    Query(params): Query<Vec<(String, String)>>,
) -> AppResult<Response> {
    if provider != SHOPIFY {
        return Err(AppError::NotFound);
    }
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
        store::take_oauth_state(&state.db, oauth_state, SHOPIFY, state.clock.now())
            .await?
            .ok_or(AppError::NotFound)?;
    let shop = shops::by_id(&state.db, shop_id)
        .await?
        .ok_or(AppError::NotFound)?;

    let outcome = match get("code") {
        Some(code) => finish(&state, &shop, code, &params).await,
        // The owner pressed Cancel, or Shopify refused.
        None => Err(invalid("Shopify sent no code")),
    };
    match outcome {
        Ok(()) => {
            tracing::info!(shop = %shop.domain, "Shopify connected");
            refresher::refresh_shop(&state, &shop, false).await;
            Ok(Redirect::to(&format!("/s/{link}?connected={SHOPIFY}")).into_response())
        }
        Err(error) => {
            tracing::warn!(shop = %shop.domain, %error, "connecting Shopify failed");
            Ok(Redirect::to(&format!("/s/{link}?error={SHOPIFY}")).into_response())
        }
    }
}

/// `POST /s/<link>/disconnect/shopify`
pub async fn disconnect(
    State(state): State<AppState>,
    Path((link, provider)): Path<(String, String)>,
) -> AppResult<Response> {
    let shop = shop_for(&state, &link).await?;
    if provider != SHOPIFY {
        return Err(AppError::NotFound);
    }
    store::delete_credential(&state.db, shop.id, SHOPIFY).await?;
    tracing::info!(shop = %shop.domain, "Shopify disconnected");
    refresher::refresh_shop(&state, &shop, false).await;
    Ok(Redirect::to(&format!("/s/{link}?disconnected={SHOPIFY}")).into_response())
}
