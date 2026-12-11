//! pinshuo-mini-proxy:Windows 前端的代理进程。
//!
//! TSF 的 DLL 会被加载进每个应用,不能带 gRPC;它只通过命名管道把按键交给这个进程,
//! 这里用前端核心的拼音控制器连 Gateway。每个用户一个代理(单实例)。
//!
//! Gateway 地址:环境变量 PINSHUO_MINI_GATEWAY,没有就读 %APPDATA%\pinshuo-mini\frontend.toml 的 gateway 键(见 `addr`)。
//! 都没有时用默认地址 tcp:127.0.0.1:7001;写了但无效的值报错退出,不退回默认地址凑合。
//!
//! 参数:`--pipe <名字>` 或环境变量 PINSHUO_MINI_TSF_PIPE 指定管道名(测试用,不占单实例互斥量)。

use std::process::ExitCode;

fn env_get(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn main() -> ExitCode {
    // 管道名:空 = 当前用户的默认管道。
    let mut pipe_name = env_get("PINSHUO_MINI_TSF_PIPE").unwrap_or_default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--pipe" {
            if let Some(v) = args.next() {
                pipe_name = v;
            }
        }
    }

    // 单实例:同一登录会话里只有一个代理。测试用管道名时跳过(它用自己的管道名)。
    #[cfg(windows)]
    let _instance = if pipe_name.is_empty() {
        match pinshuo_mini_tsf_proxy::winpipe::SingleInstance::acquire() {
            Some(guard) => Some(guard),
            None => return ExitCode::SUCCESS, // 已有一个代理在跑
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
