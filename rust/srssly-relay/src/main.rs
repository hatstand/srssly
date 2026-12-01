use std::process::ExitCode;

use clap::Parser;
use srssly_relay::Config;

/// The Srssly sync relay. Every flag can also be set by its `SRSSLY_*`
/// environment variable.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(flatten)]
    config: Config,
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = Cli::parse().config;
    let store = match srssly_relay::Store::open(&config.database) {
        Ok(store) => store,
        Err(e) => {
            eprintln!("srssly-relay: {}: {e}", config.database.display());
            return ExitCode::FAILURE;
        }
    };
    let listener = match tokio::net::TcpListener::bind(config.listen).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("srssly-relay: can't listen on {}: {e}", config.listen);
            return ExitCode::FAILURE;
        }
    };
    eprintln!("srssly-relay: {} on {}", config.origin, config.listen);
    let relay = srssly_relay::Relay::new(config, store);
    let served = axum::serve(listener, srssly_relay::router(relay))
        .with_graceful_shutdown(shutdown())
        .await;
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("srssly-relay: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Resolves on Ctrl-C or SIGTERM (what systemd and Docker send).
async fn shutdown() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("can install a SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}
