//! Gateway 命令行入口。加载配置、登记后端、运行后台任务,直到收到 Ctrl-C。
//!
//! M3 只做后端登记、能力发现和健康检查;前端监听(ClientService)在 M4 加入,配置里的 `gateway.listen` 暂时只校验。
//! 输出只包含能力状态的变化、地址和错误码,不含拼音内容。
//!
//! 退出码:0 正常退出(Ctrl-C);1 启动失败(后端声明冲突、信号注册失败);2 命令行或配置无效,未启动。

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use pinshuo_gateway::{Gateway, GatewayConfig, Snapshot};

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-gateway",
    version,
    about = "拼说mini Gateway:登记后端、发现能力、健康检查与降级"
)]
struct Cli {
    /// 配置文件路径(TOML)。示例见 deploy/gateway.example.toml
    #[arg(long, value_name = "PATH")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let config = match GatewayConfig::load(&cli.config) {
        Ok(config) => config,
        Err(err) => {
            eprintln!("配置无效:{err}");
            return ExitCode::from(2);
        }
    };
    let mut interrupt =
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
            Ok(stream) => stream,
            Err(err) => {
                eprintln!("注册 Ctrl-C 处理失败:{err}");
                return ExitCode::FAILURE;
            }
        };

    let gateway = match Gateway::start(config).await {
        Ok(gateway) => gateway,
        Err(err) => {
            eprintln!("启动失败:{err}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("Gateway 已启动,登记 {} 个后端", gateway.config().backend.len());

    let mut updates = gateway.subscribe();
    let mut current = gateway.snapshot();
    report_changes(None, &current);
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
    eprintln!("收到退出信号,停止服务");
    ExitCode::SUCCESS
}

/// 输出发生变化的能力状态。
fn report_changes(previous: Option<&Snapshot>, current: &Snapshot) {
    for status in &current.capabilities {
        let before = previous.and_then(|snapshot| snapshot.capability(status.capability));
        if before == Some(status) {
            continue;
        }
        let route = status.route.as_deref().unwrap_or("无");
        eprintln!(
            "能力 {}:{} 路由 {} 原因 {:?} {}",
            status.capability, status.state, route, status.reason, status.detail
        );
    }
}
