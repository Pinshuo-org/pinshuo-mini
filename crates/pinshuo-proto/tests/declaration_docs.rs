//! The spec document and the registries in code must stay in sync: the features and labels
//! registered in `protocol/engine/features.md` must be exactly `pinshuo_proto::feature::KNOWN` and
//! `label::KNOWN`. If one side is added and the other forgotten, this test fails.

use std::collections::BTreeSet;

use pinshuo_proto::{feature, label};

const FEATURES_MD: &str = include_str!("../../../protocol/engine/features.md");

/// Returns the backtick-quoted content of the first column of each table row in one section (from `## Heading` to the next `## `).
fn first_column(section: &str) -> BTreeSet<String> {
    let mut lines = FEATURES_MD.lines().skip_while(|l| !l.starts_with(&format!("## {section}")));
    lines.next().unwrap_or_else(|| panic!("no section \"{section}\" in features.md"));
    lines
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| l.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name.to_string()))
        .collect()
}

#[test]
fn registered_features_match_the_documentation() {
    let documented = first_column("Registered features");
    let in_code: BTreeSet<String> = feature::KNOWN
        .iter()
        .map(|(key, _)| key.strip_prefix("feature.pinshuo.dev/").expect("feature key is under feature.pinshuo.dev").to_string())
        .collect();
    assert_eq!(documented, in_code, "the feature table in features.md and feature::KNOWN differ");
}

#[test]
fn registered_labels_match_the_documentation() {
    let documented = first_column("Registered labels");
    let in_code: BTreeSet<String> = label::KNOWN.iter().map(|k| k.to_string()).collect();
    assert_eq!(documented, in_code, "the label table in features.md and label::KNOWN differ");
}

#[test]
fn every_known_feature_has_revision_one_in_the_documentation() {
    assert!(FEATURES_MD.contains("All revision numbers are `1`"));
    assert!(feature::KNOWN.iter().all(|(_, revision)| *revision == 1));
}
