//! Gateway command-line entry point. Loads the configuration, binds the frontend listener, registers backends, and serves the frontend until Ctrl-C is received;
//! then releases all sessions and deletes the socket file.
//!
//! Startup order: configuration -> register Ctrl-C -> bind the frontend address -> start the Gateway (connects to backends) -> serve.
//! Binding completes before any backend is touched: an address in use, an existing socket path, or a missing parent directory are all reported at that step, and no backend is connected.
//! Output contains only capability status changes, addresses and error codes, never pinyin content.
//!
//! Exit codes: 0 normal exit (Ctrl-C, sessions released); 1 startup failure (listen address in use, socket path already exists, parent directory missing,
//! backend declaration conflict, signal registration failure), or an error during shutdown; 2 invalid command line or configuration, not started.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use pinshuo_gateway::{FrontendListener, Gateway, GatewayConfig, Snapshot};

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-gateway",
    version,
    about = "Pinshuo mini Gateway: registers backends, discovers capabilities, checks health and degrades, and serves the frontend"
)]
struct Cli {
    /// Configuration file path (TOML). See deploy/gateway.example.toml for an example
    #[arg(long, value_name = "PATH")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let config = match GatewayConfig::load(&cli.config) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("invalid configuration: {err}");
            return ExitCode::from(2);
        }
    };
    let mut interrupt =
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
            Ok(stream) => stream,
            Err(err) => {
                eprintln!("failed to register Ctrl-C handler: {err}");
                return ExitCode::FAILURE;
            }
        };

    if let pinshuo_gateway::ListenAddress::Tcp(addr) = &config.gateway.listen {
        if !addr.ip().is_loopback() {
            // The frontend protocol has no authentication: this only warns; whether the port is exposed is decided by deployment (compose.tcp.yaml maps it only to the host's 127.0.0.1).
            eprintln!("note: the frontend listens on {addr}, which is not a loopback address; make sure the container port is mapped only to the host's 127.0.0.1");
        }
    }
    // Bind the frontend address first: on failure, no backend has been connected yet.
    let listener = match FrontendListener::bind(&config.gateway.listen).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("startup failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let socket_path = listener.socket_path().map(Path::to_path_buf);

    let gateway = match Gateway::start(config).await {
        Ok(gateway) => Arc::new(gateway),
        Err(err) => {
            eprintln!("startup failed: {err}");
            // The socket file created during binding is deleted by this process, not left for the next start.
            remove_socket_file(socket_path.as_deref());
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "Gateway started, {} backend(s) registered",
        gateway.config().backend.len()
    );

    let mut updates = gateway.subscribe();
    let mut current = gateway.snapshot();
    report_changes(None, &current);

    let server = listener.serve(gateway.clone());
    match (server.local_addr(), server.socket_path()) {
        (Some(addr), _) => eprintln!("frontend service listening on tcp:{addr}"),
        (None, Some(path)) => eprintln!("frontend service listening on unix:{}", path.display()),
        (None, None) => eprintln!("frontend service listening"),
    }

    loop {
        tokio::select! {
            _ = interrupt.recv() => break,
            changed = updates.changed() => {
                if changed.is_err() {
                    break;
                }
                let previous = std::mem::replace(&mut current, updates.borrow_and_update().clone());
                report_changes(Some(&previous), &current);
            }
        }
    }
    eprintln!("exit signal received; releasing sessions and stopping the service");
    if let Err(err) = server.shutdown().await {
        eprintln!("error during shutdown: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Deletes the socket file created by this process. Ignored if the file no longer exists.
fn remove_socket_file(path: Option<&Path>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}

/// Prints capability status that has changed.
fn report_changes(previous: Option<&Snapshot>, current: &Snapshot) {
    for status in &current.capabilities {
        let before = previous.and_then(|snapshot| snapshot.capability(status.capability));
        if before == Some(status) {
            continue;
        }
        let route = status.route.as_deref().unwrap_or("none");
        eprintln!(
            "capability {}: {} route {} reason {:?} {}",
            status.capability, status.state, route, status.reason, status.detail
        );
    }
}
