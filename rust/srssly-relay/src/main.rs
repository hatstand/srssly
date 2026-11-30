use std::process::ExitCode;

use srssly_relay::Config;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(e) => {
            eprintln!("srssly-relay: {e}");
            return ExitCode::FAILURE;
        }
    };
    let store = match srssly_relay::Store::open(&config.database) {
        Ok(store) => store,
        Err(e) => {
            eprintln!("srssly-relay: {}: {e}", config.database.display());
            return ExitCode::FAILURE;
        }
    };
    match std::env::args().nth(1).as_deref() {
        None => {}
        // After restoring a backup: cursors from before it must reset.
        Some("new-generation") => {
            return match store.new_generation() {
                Ok(_) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("srssly-relay: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        // A single-use sign-up token for SRSSLY_REGISTRATION=invite.
        Some("invite") => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            return match store.new_invite(now.map_or(0, |d| d.as_secs())) {
                Ok(token) => {
                    println!("{token}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("srssly-relay: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(other) => {
            eprintln!(
                "srssly-relay: unknown command {other}; usage: srssly-relay [new-generation | invite]"
            );
            return ExitCode::FAILURE;
        }
    }
    let listener = match tokio::net::TcpListener::bind(config.listen).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("srssly-relay: can't listen on {}: {e}", config.listen);
            return ExitCode::FAILURE;
        }
    };
    eprintln!("srssly-relay: {} on {}", config.origin, config.listen);
    let relay = srssly_relay::Relay::new(config, store);
    tokio::spawn(sweep_hourly(relay.clone()));
    let app = srssly_relay::router(relay);
    let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let served = axum::serve(listener, app)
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

/// Expires mailboxes and compacts tombstones once an hour.
async fn sweep_hourly(relay: std::sync::Arc<srssly_relay::Relay>) {
    let mut hourly = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        hourly.tick().await;
        let relay = relay.clone();
        let swept = tokio::task::spawn_blocking(move || relay.store.sweep((relay.now)())).await;
        if let Ok(Err(e)) = swept {
            eprintln!("srssly-relay: sweep: {e}");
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
