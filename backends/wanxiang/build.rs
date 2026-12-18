//! Build script: locates librime's header files (librime-devel is installed, and the `librime.so` symlink used for linking is present).
//! Then links librime and opens `pinshuo_rime`. The headers themselves are not compiled: the Rust side declares librime's C structs directly (see `src/rime.rs`).
//! If they are not found, it does not fail; it builds in "no engine" mode: the service still starts, and the health status reports the missing dependency.
//! This way other commands in the root workspace do not fail to build when librime is missing on this machine.
//! The header directory can be set with the environment variable `PINSHUO_RIME_INCLUDE`; the library directory relies on the linker's default search path (or `RUSTFLAGS=-L`).

use std::path::PathBuf;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(pinshuo_rime)");
    println!("cargo:rerun-if-env-changed=PINSHUO_RIME_INCLUDE");

    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("PINSHUO_RIME_INCLUDE") {
        dirs.push(PathBuf::from(dir));
    }
    dirs.push(PathBuf::from("/usr/include"));
    dirs.push(PathBuf::from("/usr/local/include"));

    // Re-check whenever the headers are installed or removed; otherwise Cargo keeps using the cached result (if the script ran once before librime-devel was installed,
    // the "no engine" warning is replayed, and the real librime tests are not compiled at all).
    // When found, watch that one header; when not found, watch all candidate paths: Cargo treats a nonexistent path as "changed", so this script reruns on every build (it is quick),
    // and the first build after installation re-checks.
    let found = dirs.iter().map(|d| d.join("rime_api.h")).find(|p| p.is_file());
    match &found {
        Some(header) => println!("cargo:rerun-if-changed={}", header.display()),
        None => {
            for dir in &dirs {
                println!("cargo:rerun-if-changed={}", dir.join("rime_api.h").display());
            }
        }
    }

    if found.is_some() {
        println!("cargo:rustc-link-lib=rime");
        println!("cargo:rustc-cfg=pinshuo_rime");
    } else {
        println!(
            "cargo:warning=rime_api.h not found (requires librime-devel): the Wanxiang backend is built in no-engine mode, and the health status will report the missing dependency"
        );
    }
}
