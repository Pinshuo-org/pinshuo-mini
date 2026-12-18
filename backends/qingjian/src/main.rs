//! Pinshuo Qingjian backend: driven by `qingjian-core`, declares pinyin capability only.
//! The protocol layer (gRPC service, sessions, candidate snapshots) is the Wanxiang backend library; this crate only wires up Qingjian's `Engine`.
//! License: links Qingjian Core, so the whole binary is distributed under GPL-3.0-or-later.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use pinshuo_backend_wanxiang::engine::{Engine as ProtoEngine, EngineConfig, Health};
use pinshuo_backend_wanxiang::server::{start, ListenAddr};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use pinshuo_backend_qingjian::ime::QingjianIme;

#[derive(Debug, Parser)]
#[command(name = "pinshuo-backend-qingjian", version, about = "Pinshuo Qingjian backend: driven by qingjian-core, providing pinyin only")]
struct Cli {
    /// Listen address: unix:/absolute path, or tcp:127.0.0.1:port (loopback addresses only)
    #[arg(long, value_name = "ADDR")]
    listen: ListenAddr,

    /// Engine identifier, written into the capability declaration
    #[arg(long, value_name = "ID", default_value = "qingjian")]
    engine_id: String,

    /// Dictionary file (Qingjian's dict.qj or dict.tsv). The image bundles the sample dictionary from the Qingjian repository (very small, enough for demos only),
    /// the real dictionary is fetched with `tools/release/dicts-fetch.py` and mounted read-only at run time
    #[arg(long, value_name = "FILE", default_value = "/usr/share/pinshuo/qingjian/dict.tsv")]
    dict: PathBuf,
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
            eprintln!("pinshuo-backend-qingjian: startup failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "pinshuo-backend-qingjian: listening {} engine {} capability pinyin",
        server.addr(),
        cli.engine_id
    );

    // Dictionary loading (the real dictionary is tens of MB, memory-mapped) runs on a blocking thread; meanwhile the health status is "starting".
    let boot = proto.clone();
    let dict = cli.dict.clone();
    tokio::task::spawn_blocking(move || match Dictionary::from_path(&dict) {
        Ok(dictionary) => {
            eprintln!("pinshuo-backend-qingjian: dictionary loaded ({} entries)", dictionary.len());
            boot.attach(Arc::new(QingjianIme::new(Engine::new(dictionary))));
        }
        Err(e) => {
            eprintln!("pinshuo-backend-qingjian: dictionary load failed: {e}");
            boot.set_health(Health::DependencyMissing(format!("dictionary {} failed to load", dict.display())));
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
            eprintln!("pinshuo-backend-qingjian: run failed: {e}");
            ExitCode::FAILURE
        }
    }
}
