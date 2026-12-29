//! Pinshuo mini for macOS: the InputMethodKit server. macOS starts it from `PinshuoMini.app` when the user switches to Pinshuo mini.
//!
//! `pinshuo-mini-macos` with no arguments runs the server. `--register [bundle]` registers and enables the input source for the current user,
//! `--disable` disables it, `--version` prints the version. On other systems the binary only prints that it needs macOS.

mod logger;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    mac::main()
}

#[cfg(not(target_os = "macos"))]
fn main() -> std::process::ExitCode {
    let _ = logger::FileLog::default_path;
    eprintln!("pinshuo-mini-macos: this is the macOS input method; it runs on macOS only");
    std::process::ExitCode::from(2)
}
