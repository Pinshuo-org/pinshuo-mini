//! Protocol contract: the descriptors in the generated code must keep the content frozen in `tests/frozen/*.txt`
//! (additions only, no edits or deletions), and must satisfy protobuf's evolution rules.
//!
//! The frozen manifest lists each rpc, message field (number, type, whether repeated, which oneof it belongs to),
//! enum value, and the numbers and names of `reserved` entries.
//! Removed fields and enum values must be kept as `reserved`, so nobody reuses their numbers later.
//! After changing a `.proto`, regenerate the manifest with `PINSHUO_UPDATE_FROZEN=1 cargo test -p pinshuo-proto --test protocol_contract`,
//! then check that `git diff` shows no deleted lines.

use std::collections::{BTreeSet, HashSet};

use pinshuo_proto::{CLIENT_PROTOCOL_VERSION, ENGINE_PROTOCOL_MAJOR, FILE_DESCRIPTOR_SET};
use prost::Message;
use prost_types::field_descriptor_proto::Label;
use prost_types::{DescriptorProto, EnumDescriptorProto, FileDescriptorProto, FileDescriptorSet};

const HEADER: &str = "# Frozen protocol manifest, compared by the test tests/protocol_contract.rs. Additions only; no edits or deletions. After changing a .proto, regenerate it with PINSHUO_UPDATE_FROZEN=1 cargo test -p pinshuo-proto --test protocol_contract, and check that git diff shows no deleted lines.";

fn file(package: &str) -> FileDescriptorProto {
    let set = FileDescriptorSet::decode(FILE_DESCRIPTOR_SET).expect("descriptor can be decoded");
    set.file
        .into_iter()
        .find(|f| f.package() == package)
        .unwrap_or_else(|| panic!("no package {package}"))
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

/// Writes one package's descriptor as a manifest (one fact per line). The format is the same as `tests/frozen/*.txt`.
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
        std::fs::write(&full, current.join("\n") + "\n").expect("write frozen manifest");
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
        "frozen content in {package} was changed or deleted (make incompatible changes in a new v2 package):\n{}",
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
                assert!(seen.insert(x.number()), "{package} {}.{} has duplicate field number {}", m.name(), x.name(), x.number());
                assert!(
                    !reserved.contains(&x.number()),
                    "{package} {}.{} uses reserved field number {}",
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
            let zero = e.value.iter().find(|v| v.number() == 0).unwrap_or_else(|| panic!("{} has no 0 value", e.name()));
            assert!(zero.name().ends_with("_UNSPECIFIED"), "the 0 value of {} must be *_UNSPECIFIED", e.name());
            let reserved: BTreeSet<i32> = e.reserved_range.iter().flat_map(|r| r.start()..=r.end()).collect();
            for v in &e.value {
                assert!(!reserved.contains(&v.number()), "{} uses reserved enum value {}", e.name(), v.name());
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

/// Mini only does pinyin: the protocol should contain no speech RPCs or fields (they remain only as reserved numbers from the full edition).
#[test]
fn speech_is_not_part_of_the_mini_protocol() {
    let mut all = Vec::new();
    all.extend(dump(&file("pinshuo.engine.v1")));
    all.extend(dump(&file("pinshuo.client.v1")));
    let speech: Vec<_> = all
        .iter()
        .filter(|l| (l.starts_with("rpc ") || l.starts_with("field ") || l.starts_with("message ")) && l.to_lowercase().contains("speech"))
        .collect();
    assert!(speech.is_empty(), "the protocol should not contain speech: {speech:?}");
}

#[test]
fn the_frozen_files_agree_with_the_current_dump_when_nothing_was_added() {
    // Every line in the manifest is in the current descriptor (guaranteed by the two tests above). Conversely, new content
    // must update the manifest at the same time, so the manifest always remains a complete record of the protocol, not a stale part of it.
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
            "{package} has new content that the manifest does not record; regenerate the manifest with PINSHUO_UPDATE_FROZEN=1:\n{added:?}"
        );
    }
}
