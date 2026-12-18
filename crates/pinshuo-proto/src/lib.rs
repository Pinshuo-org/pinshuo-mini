//! Generated code for the Pinshuo mini protocols: the engine protocol and the client protocol (both are pinyin subsets of the full edition).
//!
//! Only generates and exports; no business logic. The protocol text is in the `.proto` files under `protocol/`.

/// Major version of the engine protocol. Backends report it in `protocol.major` of `GetCapabilities`; the Gateway routes only to backends with the same major version.
pub const ENGINE_PROTOCOL_MAJOR: u32 = 1;

/// Minor version of the engine protocol. Incremented when features or optional fields are added; only for records, not part of compatibility decisions.
pub const ENGINE_PROTOCOL_MINOR: u32 = 1;

mod declaration;
pub use declaration::{
    feature, label, Capability, Issue, Level, MAX_NAME_CHARS, MAX_PREFIX_CHARS, MAX_TOTAL_BYTES,
    MAX_VALUE_BYTES, RESERVED_DOMAIN,
};

/// Client protocol version (frontend and Gateway). The Gateway reports it in `OpenSession` and `GetCapabilities`.
pub const CLIENT_PROTOCOL_VERSION: u32 = 1;

// The generated code is nested by protobuf package name (pinshuo::<name>::v1); externally the short paths `pinshuo_proto::engine` and `client` are used.
mod pinshuo {
    pub mod engine {
        pub mod v1 {
            tonic::include_proto!("pinshuo.engine.v1");
        }
    }
    pub mod client {
        pub mod v1 {
            tonic::include_proto!("pinshuo.client.v1");
        }
    }
}

/// Engine protocol between the Gateway and backends (`pinshuo.engine.v1`).
pub use pinshuo::engine::v1 as engine;

/// Client protocol between the frontend and the Gateway (`pinshuo.client.v1`).
pub use pinshuo::client::v1 as client;

/// FileDescriptorSet (serialized form) of all protocols. The contract tests use it to check field numbers, names and evolution rules.
pub const FILE_DESCRIPTOR_SET: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/pinshuo_descriptor.bin"));
