//! Pulseboard server entry point.
//!
//! With no arguments (or `serve`) it serves the device API, the admin page
//! and the settings pages until Ctrl-C. With any other argument it runs one
//! admin command and exits. See `pulseboardserver help`.

use clap::Parser;
use pulseboardserver::cli::{self, Cli, Command};
use pulseboardserver::config::Config;
use pulseboardserver::state::AppState;
use pulseboardserver::{http, refresher};
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() {
    // Asked for help or the version, or given a command line it cannot
    // read, clap prints what is needed and the program ends here.
    let command = Cli::parse().command;
    let serving = matches!(command, None | Some(Command::Serve));
    // Admin commands print their own output; keep the log out of the way.
    let default_level = if serving { "info" } else { "warn" };
    fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| default_level.into()))
        .with_writer(std::io::stderr)
        .init();

    let result = async {
        let state = AppState::build(Config::from_env()?).await?;
        match command {
            None | Some(Command::Serve) => serve(state).await,
            Some(command) => {
                print!("{}", cli::execute(&state, command).await?);
                Ok(())
            }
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
