//! pinshuo-mini-proxy: the proxy process of the Windows frontend.
//!
//! The TSF DLL is loaded into every application and cannot carry gRPC; it hands key events to this process only through a named pipe,
//! and this process uses the frontend core's pinyin controller to connect to the Gateway. One proxy per user (single instance).
//!
//! Gateway address: environment variable PINSHUO_MINI_GATEWAY, otherwise read %APPDATA%\pinshuo-mini\frontend.toml gateway key (see `addr`).
//! if neither is set, the default address tcp:127.0.0.1:7001 is used; an invalid value that is set makes the process exit with an error and never falls back to the default.
//!
//! Arguments: `--pipe <name>` or the environment variable PINSHUO_MINI_TSF_PIPE sets the pipe name (for tests; does not take the single-instance mutex).

use std::process::ExitCode;

fn env_get(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn main() -> ExitCode {
    // Pipe name: empty means the current user's default pipe.
    let mut pipe_name = env_get("PINSHUO_MINI_TSF_PIPE").unwrap_or_default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--pipe" {
            if let Some(v) = args.next() {
                pipe_name = v;
            }
        }
    }

    // Single instance: only one proxy per logon session. Skipped when a test pipe name is used (it has its own pipe name).
    #[cfg(windows)]
    let _instance = if pipe_name.is_empty() {
        match pinshuo_mini_tsf_proxy::winpipe::SingleInstance::acquire() {
            Some(guard) => Some(guard),
            None => return ExitCode::SUCCESS, // a proxy is already running
        }
    } else {
        None
    };

    let address = match pinshuo_mini_tsf_proxy::addr::resolve_from_environment(&env_get) {
        Ok(a) => a,
        Err(e) => {
            pinshuo_mini_tsf_proxy::log::warn(&format!("not started: {e}"));
            return ExitCode::from(1);
        }
    };
    run(pipe_name, address)
}

#[cfg(windows)]
fn run(pipe_name: String, address: pinshuo_frontend_core::GatewayAddress) -> ExitCode {
    use pinshuo_mini_tsf_proxy::log;
    use pinshuo_mini_tsf_proxy::server::Server;
    use pinshuo_mini_tsf_proxy::winpipe::{install_ctrl_handler, PipeListener};

    let listener = match PipeListener::create(&pipe_name) {
        Ok(l) => l,
        Err(e) => {
            log::warn(&format!("not started: {e}"));
            return ExitCode::from(1);
        }
    };
    let mut server = match Server::start(listener, &address) {
        Ok(s) => s,
        Err(e) => {
            log::warn(&format!("not started: {e}"));
            return ExitCode::from(1);
        }
    };
    install_ctrl_handler(server.quit_handle());
    log::info("listening");
    server.wait();
    server.stop();
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn run(_pipe_name: String, _address: pinshuo_frontend_core::GatewayAddress) -> ExitCode {
    pinshuo_mini_tsf_proxy::log::warn("the named-pipe server only exists on Windows; the logic is tested through the library on this platform");
    ExitCode::from(2)
}
