//! IBus 引擎进程 `ibus-engine-pinshuo-mini`。
//!
//! 用法:`ibus-engine-pinshuo-mini [--ibus]`
//! - `--ibus`  由 `ibus-daemon` 按组件文件的 `<exec>` 启动(安装后的方式):只请求总线名,组件已由守护进程读过。
//! - 不带     自己向守护进程注册组件(开发时手动运行)。
//!
//! Gateway 地址见 [`pinshuo_ibus::config`]:环境变量、配置文件、默认 socket,都没有就不启动(不用别的地址凑合)。

use std::ffi::CString;
use std::io::ErrorKind;
use std::process::ExitCode;
use std::rc::Rc;

use glib::prelude::*;
use glib::translate::*;
use pinshuo_frontend_core::{Client, Connection, DEFAULT_CALL_TIMEOUT, GATEWAY_ADDR_ENV};
use pinshuo_ibus::config;
use pinshuo_ibus::engine::{self, PinshuoMiniEngine};
use pinshuo_ibus::ffi;
use pinshuo_ibus::host::log_warn;

const COMPONENT_NAME: &str = "org.pinshuo.IBus.Mini";
const ENGINE_NAME: &str = "pinshuo-mini";

fn cstr(s: &str) -> CString {
    CString::new(s).expect("no NUL in a literal")
}

/// 读三级来源:环境变量、配置文件、XDG_RUNTIME_DIR 下的默认 socket。
fn gateway_address() -> Result<pinshuo_frontend_core::GatewayAddress, String> {
    let env = std::env::var(GATEWAY_ADDR_ENV).ok();
    let config_home = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.config")));
    let config_text = match config_home.map(|dir| format!("{dir}/{}", config::CONFIG_RELATIVE_PATH)) {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("读取 {path} 失败: {}", e.kind())),
        },
        None => None,
    };
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
    config::resolve(env.as_deref(), config_text.as_deref(), runtime_dir.as_deref())
}

fn main() -> ExitCode {
    let mut launched_by_daemon = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--ibus" => launched_by_daemon = true,
            other => {
                eprintln!("ibus-engine-pinshuo-mini: unknown argument '{other}'");
                return ExitCode::from(2);
            }
        }
    }

    let address = match gateway_address() {
        Ok(address) => address,
        Err(error) => {
            eprintln!("ibus-engine-pinshuo-mini: not started: {error}");
            return ExitCode::from(1);
        }
    };
    let connection = match Connection::new(&address) {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("ibus-engine-pinshuo-mini: not started: {error}");
            return ExitCode::from(1);
        }
    };
    engine::configure(Rc::new(Client::new(connection, DEFAULT_CALL_TIMEOUT, "ibus")));

    // SAFETY: 以下是 libibus 的初始化和注册,都在主线程上,参数是有效的 C 字符串。
    unsafe {
        ffi::ibus_init();
        // 手写 FFI 的运行时核对:libibus 的 IBusEngine 布局和这里不一致就不启动(见 ffi.rs)。
        if let Err(message) = ffi::verify_layout() {
            eprintln!("ibus-engine-pinshuo-mini: {message}");
            return ExitCode::from(1);
        }
        let bus = ffi::ibus_bus_new();
        if ffi::ibus_bus_is_connected(bus) == 0 {
            eprintln!("ibus-engine-pinshuo-mini: not connected to the ibus daemon");
            return ExitCode::from(1);
        }
        let main_loop = glib::MainLoop::new(None, false);
        // 守护进程断开(退出、重启)时引擎也退出,由守护进程按需重新拉起。
        let bus_object: glib::Object = from_glib_none(bus as *mut glib::gobject_ffi::GObject);
        let quit_loop = main_loop.clone();
        bus_object.connect_local("disconnected", false, move |_| {
            quit_loop.quit();
            None
        });
        let factory = ffi::ibus_factory_new(ffi::ibus_bus_get_connection(bus));
        ffi::ibus_factory_add_engine(factory, cstr(ENGINE_NAME).as_ptr(), PinshuoMiniEngine::static_type().into_glib());
        if launched_by_daemon {
            ffi::ibus_bus_request_name(bus, cstr(COMPONENT_NAME).as_ptr(), 0);
        } else {
            let component = ffi::ibus_component_new(
                cstr(COMPONENT_NAME).as_ptr(),
                cstr("拼说mini").as_ptr(),
                cstr("0.1").as_ptr(),
                cstr("Apache-2.0").as_ptr(),
                cstr("pinshuo").as_ptr(),
                cstr("").as_ptr(),
                cstr("").as_ptr(),
                cstr("pinshuo-mini").as_ptr(),
            );
            let desc = ffi::ibus_engine_desc_new(
                cstr(ENGINE_NAME).as_ptr(),
                cstr("拼说mini").as_ptr(),
                cstr("拼音输入").as_ptr(),
                cstr("zh").as_ptr(),
                cstr("Apache-2.0").as_ptr(),
                cstr("pinshuo").as_ptr(),
                cstr("").as_ptr(),
                cstr("default").as_ptr(),
            );
            ffi::ibus_component_add_engine(component, desc);
            if ffi::ibus_bus_register_component(bus, component) == 0 {
                log_warn("register_component failed");
                return ExitCode::from(1);
            }
        }
        main_loop.run();
    }
    ExitCode::SUCCESS
}
