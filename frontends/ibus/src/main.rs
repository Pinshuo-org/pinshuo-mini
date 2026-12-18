//! IBus engine process `ibus-engine-pinshuo-mini`.
//!
//! Usage: `ibus-engine-pinshuo-mini [--ibus]`
//! - `--ibus`  started by `ibus-daemon` through the component file's `<exec>` (the installed way): only requests the bus name, since the daemon has already read the component.
//! - no flag   registers the component with the daemon itself (manual run during development).
//!
//! For the Gateway address see [`pinshuo_ibus::config`]: environment variable, config file, default socket. If none is set, it does not start (it does not fall back to another address).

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

/// Reads the three sources: environment variable, config file, and the default socket under XDG_RUNTIME_DIR.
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
            Err(e) => return Err(format!("failed to read {path}: {}", e.kind())),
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

    // SAFETY: the following is libibus initialization and registration, all on the main thread, with valid C string arguments.
    unsafe {
        ffi::ibus_init();
        // Runtime check of the hand-written FFI: if libibus's IBusEngine layout differs from this one, do not start (see ffi.rs).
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
        // When the daemon disconnects (exit, restart) the engine exits too; the daemon starts it again when needed.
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
