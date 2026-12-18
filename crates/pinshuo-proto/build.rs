//! Generates Rust code (client and server stubs) from protocol/.
//!
//! The protocol files are listed in PROTO_FILES. To add a new protocol (for example a P2 client.proto),
//! just append one path here and export the corresponding module in lib.rs.

use std::path::PathBuf;

/// Protocol root directory: import paths are resolved relative to it, for example "engine/engine.proto".
const PROTO_ROOT: &str = "../../protocol";

const PROTO_FILES: &[&str] = &[
    "../../protocol/engine/engine.proto",
    "../../protocol/client/client.proto",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // No system protoc needed: use the protoc executable and well-known types shipped with the crate by protoc-bin-vendored.
    std::env::set_var("PROTOC", protoc_bin_vendored::protoc_bin_path()?);
    let include = protoc_bin_vendored::include_path()?;
    let include = include.to_string_lossy().into_owned();

    for file in PROTO_FILES {
        println!("cargo:rerun-if-changed={file}");
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);
    tonic_prost_build::configure()
        .file_descriptor_set_path(out_dir.join("pinshuo_descriptor.bin"))
        .compile_protos(PROTO_FILES, &[PROTO_ROOT, include.as_str()])?;
    Ok(())
}
