//! Pulseboard server entry point.
//!
//! With no arguments (or `serve`) it serves the device API, the admin page
//! and the settings pages until Ctrl-C. With any other argument it runs one
//! admin command and exits. See `pulseboardserver help`.

use pulseboardserver::config::Config;
use pulseboardserver::state::AppState;
use pulseboardserver::{cli, http, refresher};
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let serving = args.is_empty() || args[0] == "serve";
    // Admin commands print their own output; keep the log out of the way.
    let default_level = if serving { "info" } else { "warn" };
    fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| default_level.into()))
        .with_writer(std::io::stderr)
        .init();

    if matches!(
        args.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    ) {
        print!("{}", cli::USAGE);
        return;
    }
    let result = async {
        let state = AppState::build(Config::from_env()?).await?;
        if serving {
            serve(state).await
        } else {
            print!("{}", cli::run(&state, &args).await?);
            Ok(())
        }
    }
    .await;
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

async fn serve(state: AppState) -> pulseboardserver::error::Result<()> {
    let config = state.config.clone();
    if config.master_key.is_none() {
        tracing::warn!("PULSEBOARD_MASTER_KEY is not set: accounts cannot be connected");
    }
    match config.admin_token.as_deref() {
        None => tracing::warn!("PULSEBOARD_ADMIN_TOKEN is not set: there is no /admin page, and devices can only be registered with the `device register` command"),
        // It is the password for /admin and lets its holder register devices.
        Some(token) if token.len() < 24 => tracing::warn!("PULSEBOARD_ADMIN_TOKEN is short. Use a long random one: openssl rand -hex 24"),
        Some(_) => {}
    }

    // Work the numbers out once before the first device asks, then keep
    // them current in the background.
    refresher::refresh_all(&state).await?;
    refresher::spawn(state.clone());

    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, database = %config.database, "pulseboard server listening");
    axum::serve(listener, http::router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutting down");
        })
        .await?;
    Ok(())
}
