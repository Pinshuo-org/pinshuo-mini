//! Command-line entry point of the Wanxiang backend.
//!
//! Starts the gRPC service first, with health status "starting"; then, on a background thread, checks dependencies, starts librime (the first run has to deploy the Wanxiang scheme,
//! which takes over ten seconds), and attaches the engine. If startup fails or a dependency is missing, the service stays up and the health status reports the reason; the Gateway shows that path as failed, and the rest carries on.
//!
//! Exit codes: 0 normal end (Ctrl-C received); 2 invalid argument or value, not started; 1 startup or run failure.
//! Invalid values are reported as errors directly; they never silently fall back to defaults.
//!
//! Privacy: standard error contains only status, counts and paths, never pinyin or candidate text.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use pinshuo_backend_wanxiang::engine::{Engine, EngineConfig, Health};
use pinshuo_backend_wanxiang::rime::{RimeIme, RimeOptions, RimeStartError};
use pinshuo_backend_wanxiang::{start, ListenAddr};

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-backend-wanxiang",
    version,
    about = "Pinshuo Wanxiang backend: drives the Wanxiang pinyin scheme with librime, providing pinyin only"
)]
struct Cli {
    /// Listen address: unix:/absolute path, or tcp:127.0.0.1:port (loopback addresses only)
    #[arg(long, value_name = "ADDR")]
    listen: ListenAddr,

    /// Engine identifier, written into the capability declaration
    #[arg(long, value_name = "ID", default_value = "wanxiang")]
    engine_id: String,

    /// User data directory, must be writable: Wanxiang scheme files, deployment output build/, and user dictionaries all live here
    #[arg(long, value_name = "DIR", default_value = "/var/lib/pinshuo/wanxiang")]
    user_data_dir: PathBuf,

    /// Shared data directory (may be read-only). If not given, only the user data directory is used
    #[arg(long, value_name = "DIR")]
    shared_data_dir: Option<PathBuf>,

    /// Scheme identifier
    #[arg(long, value_name = "ID", default_value = "wanxiang")]
    schema: String,

    /// Maximum number of candidates per query
    #[arg(long, value_name = "N", default_value_t = 100)]
    max_candidates: usize,

    /// Deep candidate paging: how many pages may be read (5 per page). When greater than 0, key presses return only page 1, and deeper candidates are read by the Gateway through PinyinCandidates after a pause.
    /// Default 0 (off): librime runs in-process and fetching the full table takes almost no time; letting the Gateway see the full table on the first merge makes page 1 of multi-path ranking more accurate
    #[arg(long, value_name = "N", default_value_t = 0)]
    depth_pages: u32,

    /// librime log level: 0 info, 1 warning, 2 error, 3 fatal. Defaults to errors only, so content does not end up in the logs
    #[arg(long, value_name = "N", default_value_t = 2)]
    rime_log_level: i32,

    /// Full check at deployment (recompile all schemes)
    #[arg(long)]
    full_check: bool,
}

impl Cli {
    fn validate(&self) -> Result<(), String> {
        if self.engine_id.trim().is_empty() {
            return Err("engine_id must not be empty".to_string());
        }
        if self.schema.trim().is_empty() || self.schema.contains('/') {
            return Err("schema must be a scheme identifier, for example wanxiang".to_string());
        }
        if !(1..=1000).contains(&self.max_candidates) {
            return Err("max_candidates must be between 1 and 1000".to_string());
        }
        if self.depth_pages > 20 {
            return Err("depth_pages must be between 0 and 20".to_string());
        }
        if !(0..=3).contains(&self.rime_log_level) {
            return Err("rime_log_level must be between 0 and 3".to_string());
        }
        self.listen.validate().map_err(|e| e.to_string())
    }

    fn rime_options(&self) -> RimeOptions {
        RimeOptions {
            shared_data_dir: self
                .shared_data_dir
                .clone()
                .unwrap_or_else(|| self.user_data_dir.clone()),
            user_data_dir: self.user_data_dir.clone(),
            schema: self.schema.clone(),
            max_candidates: self.max_candidates,
            log_level: self.rime_log_level,
            full_check: self.full_check,
        }
    }
}

/// Starts the input method and attaches it to the engine. Blocking (the first deployment takes over ten seconds); runs on a blocking thread.
fn bring_up(engine: &Engine, options: &RimeOptions) {
    // The user directory must be writable: deployment output and user dictionaries are kept there.
    let probe = options.user_data_dir.join("build");
    if let Err(e) = std::fs::create_dir_all(&probe) {
        eprintln!("pinshuo-backend-wanxiang: user data directory is not writable: {e}");
        engine.set_health(Health::Failed("user data directory is not writable".to_string()));
        return;
    }
    let schema_file = format!("{}.schema.yaml", options.schema);
    let has_schema = [&options.user_data_dir, &options.shared_data_dir]
        .iter()
        .any(|dir| Path::new(dir).join(&schema_file).is_file());
    if !has_schema {
        eprintln!("pinshuo-backend-wanxiang: scheme file {schema_file} not found (Wanxiang data must be mounted)");
        engine.set_health(Health::DependencyMissing(format!(
            "Wanxiang scheme file {schema_file} not found; the Wanxiang data must be mounted into the user data directory"
        )));
        return;
    }
    eprintln!("pinshuo-backend-wanxiang: starting librime (the first run must deploy the scheme, which can take over ten seconds)");
    match RimeIme::start(options) {
        Ok(ime) => {
            engine.attach(Arc::new(ime));
            eprintln!("pinshuo-backend-wanxiang: Wanxiang engine ready");
        }
        Err(e @ RimeStartError::NotCompiledIn) => {
            eprintln!("pinshuo-backend-wanxiang: {e}");
            engine.set_health(Health::DependencyMissing(e.to_string()));
        }
        Err(e) => {
            eprintln!("pinshuo-backend-wanxiang: startup failed: {e}");
            engine.set_health(Health::Failed(e.to_string()));
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(msg) = cli.validate() {
        eprintln!("pinshuo-backend-wanxiang: {msg}");
        return ExitCode::from(2);
    }

    let engine = Arc::new(Engine::new(EngineConfig {
        engine_id: cli.engine_id.clone(),
        candidate_depth_pages: cli.depth_pages,
    }));
    let mut server = match start(cli.listen.clone(), engine.clone()).await {
        Ok(server) => server,
        Err(e) => {
            eprintln!("pinshuo-backend-wanxiang: startup failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "pinshuo-backend-wanxiang: listening on {} engine {} capability pinyin",
        server.addr(),
        cli.engine_id
    );

    let options = cli.rime_options();
    let boot_engine = engine.clone();
    tokio::task::spawn_blocking(move || bring_up(&boot_engine, &options));

    let closed_early = tokio::select! {
        _ = tokio::signal::ctrl_c() => None,
        closed = server.wait_closed() => Some(closed),
    };
    let result = match closed_early {
        None => server.shutdown().await,
        Some(result) => {
            eprintln!("pinshuo-backend-wanxiang: service ended (transport interrupted)");
            result
        }
    };
    // The engine (and the librime inside it) is wound down when it is dropped here.
    drop(engine);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pinshuo-backend-wanxiang: run failed: {e}");
            ExitCode::FAILURE
        }
    }
}
