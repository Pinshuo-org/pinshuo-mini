// Adds two link arguments to the cdylib:
// - soname: the C++ shell finds the library by this name.
// - nodelete: the library is not unloaded by the last dlclose. The tokio runtime threads and the destructors of thread-local variables live in the library code,
//   running them after an unload would crash (glibc pins libraries that carry TLS destructors; this is written out here explicitly rather than relying on that behavior).
fn main() {
    println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libpinshuo_mini_fcitx5_core.so");
    println!("cargo:rustc-cdylib-link-arg=-Wl,-z,nodelete");
    println!("cargo:rerun-if-changed=build.rs");
}
