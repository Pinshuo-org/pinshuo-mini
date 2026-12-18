//! Pinshuo libime backend: driven by libime, declares pinyin capability only.
//! The protocol layer (gRPC service, sessions, candidate snapshots) is the Wanxiang backend library; this crate only wires up libime.
//! License: adapter code is Apache-2.0; libime is dynamically linked (LGPL-2.1-or-later).

use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use pinshuo_backend_wanxiang::engine::{Engine as ProtoEngine, EngineConfig, Health};
use pinshuo_backend_wanxiang::server::{start, ListenAddr};

use pinshuo_backend_libime::ime::LibimeIme;

#[derive(Debug, Parser)]
#[command(name = "pinshuo-backend-libime", version, about = "Pinshuo libime backend: driven by libime, providing pinyin only")]
struct Cli {
    /// Listen address: unix:/absolute path, or tcp:127.0.0.1:port (loopback addresses only)
    #[arg(long, value_name = "ADDR")]
    listen: ListenAddr,

    /// Engine identifier, written into the capability declaration
    #[arg(long, value_name = "ID", default_value = "libime")]
    engine_id: String,

    /// libime's system pinyin dictionary (binary .dict); Fedora's libime-data installs it here
    #[arg(long, value_name = "FILE", default_value = "/usr/share/libime/sc.dict")]
    dict: String,

    /// libime's language model (.lm); zh_CN.lm in the same package
    #[arg(long, value_name = "FILE", default_value = "/usr/lib64/libime/zh_CN.lm")]
    lm: String,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let proto = Arc::new(ProtoEngine::new(EngineConfig {
        engine_id: cli.engine_id.clone(),
        ..EngineConfig::default()
    }));
    let mut server = match start(cli.listen.clone(), proto.clone()).await {
        Ok(server) => server,
        Err(e) => {
            eprintln!("pinshuo-backend-libime: startup failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("pinshuo-backend-libime: listening {} engine {} capability pinyin", server.addr(), cli.engine_id);

    // Dictionary and language model loading runs on a blocking thread; meanwhile the health status is "starting".
    let boot = proto.clone();
    let (dict, lm) = (cli.dict.clone(), cli.lm.clone());
    tokio::task::spawn_blocking(move || match LibimeIme::open(&dict, &lm) {
        Ok(ime) => {
            eprintln!("pinshuo-backend-libime: dictionary and language model loaded");
            boot.attach(Arc::new(ime));
        }
        Err(e) => {
            eprintln!("pinshuo-backend-libime: {e}");
            boot.set_health(Health::DependencyMissing(format!("libime not ready: {e}")));
        }
    });

    let closed_early = tokio::select! {
        _ = tokio::signal::ctrl_c() => None,
        closed = server.wait_closed() => Some(closed),
    };
    let result = match closed_early {
        None => server.shutdown().await,
        Some(result) => result,
    };
    drop(proto);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pinshuo-backend-libime: run failed: {e}");
            ExitCode::FAILURE
        }
    }
}
