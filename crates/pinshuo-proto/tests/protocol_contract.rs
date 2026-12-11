//! 协议契约:生成代码里的描述符必须保持 `tests/frozen/*.txt` 里冻结的内容(只能增加,不能删改),
//! 并满足 protobuf 的演进规则。
//!
//! 冻结清单列出每个 rpc、消息字段(号、类型、是否重复、属于哪个 oneof)、枚举值,以及 `reserved` 的号和名字。
//! 删掉的字段和枚举值必须用 `reserved` 留下,这样以后不会有人复用它们的号。
//! 改了 `.proto` 之后,用 `PINSHUO_UPDATE_FROZEN=1 cargo test -p pinshuo-proto --test protocol_contract`
//! 重新生成清单,再检查 `git diff` 里没有被删除的行。

use std::collections::{BTreeSet, HashSet};

use pinshuo_proto::{CLIENT_PROTOCOL_VERSION, ENGINE_PROTOCOL_MAJOR, FILE_DESCRIPTOR_SET};
use prost::Message;
use prost_types::field_descriptor_proto::Label;
use prost_types::{DescriptorProto, EnumDescriptorProto, FileDescriptorProto, FileDescriptorSet};

const HEADER: &str = "# 冻结的协议清单,由测试 tests/protocol_contract.rs 比对。只能增加,不能删改;改了 .proto 之后用 PINSHUO_UPDATE_FROZEN=1 cargo test -p pinshuo-proto --test protocol_contract 重新生成,并检查 git diff 里没有删除的行。";

fn file(package: &str) -> FileDescriptorProto {
    let set = FileDescriptorSet::decode(FILE_DESCRIPTOR_SET).expect("描述符能解码");
    set.file
        .into_iter()
        .find(|f| f.package() == package)
        .unwrap_or_else(|| panic!("没有包 {package}"))
}

fn short(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

fn type_name(field: &prost_types::FieldDescriptorProto) -> String {
    if !field.type_name().is_empty() {
        return short(field.type_name()).to_string();
    }
    let t = field.r#type();
    format!("{t:?}").to_lowercase()
}

/// 把一个包的描述符写成清单(每行一条事实)。格式和 `tests/frozen/*.txt` 相同。
fn dump(f: &FileDescriptorProto) -> Vec<String> {
    let mut out = vec![HEADER.to_string(), format!("package {}", f.package())];
    for service in &f.service {
        out.push(format!("service {}", service.name()));
        for m in &service.method {
            out.push(format!(
                "rpc {} {} {} {}",
                m.name(),
                short(m.input_type()),
                short(m.output_type()),
                if m.server_streaming() { "stream" } else { "unary" }
            ));
        }
    }
    for m in &f.message_type {
        out.push(format!("message {}", m.name()));
        for x in &m.field {
            let label = if x.label() == Label::Repeated { "repeated" } else { "single" };
            let oneof = x
                .oneof_index
                .map(|i| format!(" oneof={}", m.oneof_decl[i as usize].name()))
                .unwrap_or_default();
            out.push(format!("field {}.{} {} {} {}{}", m.name(), x.name(), x.number(), label, type_name(x), oneof));
        }
        for r in &m.reserved_range {
            for n in r.start()..r.end() {
                out.push(format!("reserved {} {}", m.name(), n));
            }
        }
        for name in &m.reserved_name {
            out.push(format!("reserved_name {} {}", m.name(), name));
        }
    }
    for e in &f.enum_type {
        out.push(format!("enum {}", e.name()));
        for v in &e.value {
            out.push(format!("value {}.{} {}", e.name(), v.name(), v.number()));
        }
        for r in &e.reserved_range {
            for n in r.start()..=r.end() {
                out.push(format!("reserved_value {} {}", e.name(), n));
            }
        }
        for name in &e.reserved_name {
            out.push(format!("reserved_value_name {} {}", e.name(), name));
        }
    }
    out
}

fn check_frozen(package: &str, path: &str, frozen: &str) {
    let current = dump(&file(package));
    if std::env::var_os("PINSHUO_UPDATE_FROZEN").is_some() {
        let full = format!("{}/tests/frozen/{path}", env!("CARGO_MANIFEST_DIR"));
        std::fs::write(&full, current.join("\n") + "\n").expect("写冻结清单");
        return;
    }
    let have: HashSet<&str> = current.iter().map(String::as_str).collect();
    let missing: Vec<&str> = frozen
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter(|l| !have.contains(l))
        .collect();
    assert!(
        missing.is_empty(),
        "{package} 里这些冻结的内容被改动或删除了(不兼容的改动要新建 v2 包):\n{}",
        missing.join("\n")
    );
}

#[test]
fn engine_protocol_keeps_its_frozen_contents() {
    check_frozen("pinshuo.engine.v1", "engine.txt", include_str!("frozen/engine.txt"));
}

#[test]
fn client_protocol_keeps_its_frozen_contents() {
    check_frozen("pinshuo.client.v1", "client.txt", include_str!("frozen/client.txt"));
}

fn all_messages(f: &FileDescriptorProto) -> &[DescriptorProto] {
    &f.message_type
}

fn all_enums(f: &FileDescriptorProto) -> &[EnumDescriptorProto] {
    &f.enum_type
}

#[test]
fn no_field_number_is_duplicated_or_reserved_and_used() {
    for package in ["pinshuo.engine.v1", "pinshuo.client.v1"] {
        let f = file(package);
        for m in all_messages(&f) {
            let mut seen = BTreeSet::new();
            let reserved: BTreeSet<i32> = m.reserved_range.iter().flat_map(|r| r.start()..r.end()).collect();
            for x in &m.field {
                assert!(seen.insert(x.number()), "{package} {}.{} 的字段号 {} 重复", m.name(), x.name(), x.number());
                assert!(
                    !reserved.contains(&x.number()),
                    "{package} {}.{} 用了已保留的字段号 {}",
                    m.name(),
                    x.name(),
                    x.number()
                );
            }
        }
    }
}

#[test]
fn every_enum_zero_value_is_unspecified_and_reserved_values_are_not_reused() {
    for package in ["pinshuo.engine.v1", "pinshuo.client.v1"] {
        let f = file(package);
        for e in all_enums(&f) {
            let zero = e.value.iter().find(|v| v.number() == 0).unwrap_or_else(|| panic!("{} 没有 0 值", e.name()));
            assert!(zero.name().ends_with("_UNSPECIFIED"), "{} 的 0 值必须是 *_UNSPECIFIED", e.name());
            let reserved: BTreeSet<i32> = e.reserved_range.iter().flat_map(|r| r.start()..=r.end()).collect();
            for v in &e.value {
                assert!(!reserved.contains(&v.number()), "{} 用了已保留的枚举值 {}", e.name(), v.name());
            }
        }
    }
}

#[test]
fn packages_and_versions_are_v1() {
    assert_eq!(ENGINE_PROTOCOL_MAJOR, 1);
    assert_eq!(CLIENT_PROTOCOL_VERSION, 1);
    for package in ["pinshuo.engine.v1", "pinshuo.client.v1"] {
        assert_eq!(file(package).package(), package);
    }
}

/// mini 只做拼音:协议里不应再有语音的 rpc 和字段(它们只以 reserved 的形式留在完整版的号上)。
#[test]
fn speech_is_not_part_of_the_mini_protocol() {
    let mut all = Vec::new();
    all.extend(dump(&file("pinshuo.engine.v1")));
    all.extend(dump(&file("pinshuo.client.v1")));
    let speech: Vec<_> = all
        .iter()
        .filter(|l| (l.starts_with("rpc ") || l.starts_with("field ") || l.starts_with("message ")) && l.to_lowercase().contains("speech"))
        .collect();
    assert!(speech.is_empty(), "协议里不该有语音:{speech:?}");
}

#[test]
fn the_frozen_files_agree_with_the_current_dump_when_nothing_was_added() {
    // 清单里的每一行都在当前描述符里(上面两个测试已保证);反过来,新增内容必须同时更新清单,
    // 这样清单才永远是协议的完整记录,而不是过期的一部分。
    for (package, frozen) in [
        ("pinshuo.engine.v1", include_str!("frozen/engine.txt")),
        ("pinshuo.client.v1", include_str!("frozen/client.txt")),
    ] {
        let frozen: HashSet<&str> = frozen.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        let current = dump(&file(package));
        let added: Vec<&String> = current
            .iter()
            .filter(|l| !l.starts_with('#') && !frozen.contains(l.as_str()))
            .collect();
        assert!(
            added.is_empty(),
            "{package} 里有清单没有记录的新内容,用 PINSHUO_UPDATE_FROZEN=1 重新生成清单:\n{added:?}"
        );
    }
}
