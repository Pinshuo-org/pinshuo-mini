//! Logging: writes only short notes such as method names, status codes and error codes, never pinyin or candidates.

pub fn line(level: &str, message: &str) {
    let text = format!("pinshuo-mini-proxy: {level}: {message}\n");
    eprint!("{text}");
    // The proxy is started in the background by the DLL and has no console: if PINSHUO_MINI_PROXY_LOG is set, the log is appended to that file (for troubleshooting).
    if let Some(path) = std::env::var_os("PINSHUO_MINI_PROXY_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(text.as_bytes());
        }
    }
    #[cfg(windows)]
    {
        use windows::core::PCSTR;
        use windows::Win32::System::Diagnostics::Debug::OutputDebugStringA;
        let mut bytes = text.into_bytes();
        bytes.push(0);
        // SAFETY: bytes ends with NUL and stays valid for the duration of the call.
        unsafe { OutputDebugStringA(PCSTR(bytes.as_ptr())) };
    }
}

pub fn info(message: &str) {
    line("info", message);
}

pub fn warn(message: &str) {
    line("warn", message);
}
