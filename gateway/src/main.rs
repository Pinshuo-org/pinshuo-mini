//! Gateway 命令行入口。加载配置、绑定前端监听、登记后端、提供前端服务,直到收到 Ctrl-C;
//! 然后释放全部会话、删除 socket 文件。
//!
//! 启动顺序:配置 → 注册 Ctrl-C → 绑定前端地址 → 启动 Gateway(连接后端) → 服务。
//! 绑定在接触后端之前完成:地址被占用、socket 路径已存在、父目录缺失都在那一步报告,后端不会被连接。
//! 输出只包含能力状态的变化、地址和错误码,不含拼音内容。
//!
//! 退出码:0 正常退出(Ctrl-C,会话已释放);1 启动失败(监听地址被占用、socket 路径已存在、父目录缺失、
//! 后端声明冲突、信号注册失败),或关闭时出错;2 命令行或配置无效,未启动。

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use pinshuo_gateway::{FrontendListener, Gateway, GatewayConfig, Snapshot};

#[derive(Debug, Parser)]
#[command(
    name = "pinshuo-gateway",
    version,
    about = "拼说mini Gateway:登记后端、发现能力、健康检查与降级,并提供前端服务"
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

    if let pinshuo_gateway::ListenAddress::Tcp(addr) = &config.gateway.listen {
        if !addr.ip().is_loopback() {
            // 前端协议没有鉴权:这里只提醒,端口要不要暴露由部署决定(compose.tcp.yaml 只映射到宿主的 127.0.0.1)。
            eprintln!("注意:前端监听 {addr},不是回环地址;确认容器端口只映射到宿主的 127.0.0.1");
        }
    }
    // 先绑定前端地址:失败时后端还没有被连接。
    let listener = match FrontendListener::bind(&config.gateway.listen).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("启动失败:{err}");
            return ExitCode::FAILURE;
        }
    };
    let socket_path = listener.socket_path().map(Path::to_path_buf);

    let gateway = match Gateway::start(config).await {
        Ok(gateway) => Arc::new(gateway),
        Err(err) => {
            eprintln!("启动失败:{err}");
            // 绑定时创建的 socket 文件由本进程删除,不留给下次启动。
            remove_socket_file(socket_path.as_deref());
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "Gateway 已启动,登记 {} 个后端",
        gateway.config().backend.len()
    );

    let mut updates = gateway.subscribe();
    let mut current = gateway.snapshot();
    report_changes(None, &current);

    let server = listener.serve(gateway.clone());
    match (server.local_addr(), server.socket_path()) {
        (Some(addr), _) => eprintln!("前端服务已监听 tcp:{addr}"),
        (None, Some(path)) => eprintln!("前端服务已监听 unix:{}", path.display()),
        (None, None) => eprintln!("前端服务已监听"),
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
    eprintln!("收到退出信号,释放会话并停止服务");
    if let Err(err) = server.shutdown().await {
        eprintln!("关闭时出错:{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// 删除本进程创建的 socket 文件。文件已不存在时忽略。
fn remove_socket_file(path: Option<&Path>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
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
