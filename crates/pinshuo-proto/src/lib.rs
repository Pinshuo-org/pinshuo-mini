//! 拼说mini 协议的生成代码:引擎协议和客户端协议(都是完整版的拼音子集)。
//!
//! 只做生成和导出,不含业务逻辑。协议正文在 `protocol/` 下的 `.proto` 文件里。

/// 引擎协议的主版本。后端在 `GetCapabilities` 的 `protocol.major` 里报告它,Gateway 只路由给主版本相同的后端。
pub const ENGINE_PROTOCOL_MAJOR: u32 = 1;

/// 引擎协议的次版本。增加特性或可选字段时加一,只用于记录,不参与兼容判断。
pub const ENGINE_PROTOCOL_MINOR: u32 = 1;

mod declaration;
pub use declaration::{
    feature, label, Capability, Issue, Level, MAX_NAME_CHARS, MAX_PREFIX_CHARS, MAX_TOTAL_BYTES,
    MAX_VALUE_BYTES, RESERVED_DOMAIN,
};

/// 客户端协议版本(前端与 Gateway)。Gateway 在 `OpenSession` 和 `GetCapabilities` 里回报它。
pub const CLIENT_PROTOCOL_VERSION: u32 = 1;

// 生成代码按 protobuf 包名嵌套(pinshuo::<名>::v1),对外用短路径 `pinshuo_proto::engine`、`client`。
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

/// Gateway 与后端之间的引擎协议(`pinshuo.engine.v1`)。
pub use pinshuo::engine::v1 as engine;

/// 前端与 Gateway 之间的客户端协议(`pinshuo.client.v1`)。
pub use pinshuo::client::v1 as client;

/// 所有协议的 FileDescriptorSet(序列化形式)。契约测试用它检查字段号、名字和演进规则。
pub const FILE_DESCRIPTOR_SET: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/pinshuo_descriptor.bin"));
