//! Reading, writing and checking the engine declaration (`GetCapabilitiesResponse`). Hand-written, not generated.
//!
//! The declaration format follows Kubernetes labels and annotations; the spec is `protocol/engine/features.md`.
//! Backends write declarations with [`GetCapabilitiesResponse::new`] and `with_*`; the Gateway reads them with
//! `feature_enabled`; the checker `pinshuo-probe` checks them with [`GetCapabilitiesResponse::validate`].

use crate::engine::{GetCapabilitiesResponse, ProtocolVersion};
use crate::{ENGINE_PROTOCOL_MAJOR, ENGINE_PROTOCOL_MINOR};

/// Feature keys (all in annotations). The value is a revision number, written as a positive decimal integer.
pub mod feature {
    /// Pinyin input.
    pub const PINYIN: &str = "feature.pinshuo.dev/pinyin";
    /// Accepts reading depth (PinyinCandidates, decision 0018). Requires declaring pinyin.
    pub const CANDIDATE_DEPTH: &str = "feature.pinshuo.dev/candidate-depth";

    /// All features registered by the project, with each one's current revision. Registered in `protocol/engine/features.md`.
    pub const KNOWN: &[(&str, u32)] = &[(PINYIN, 1), (CANDIDATE_DEPTH, 1)];

    /// The current revision of a registered feature.
    pub fn revision_of(key: &str) -> Option<u32> {
        KNOWN.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
    }
}

/// Label keys.
pub mod label {
    /// Backend kind: `ime` (input method backend).
    pub const KIND: &str = "pinshuo.dev/kind";

    /// Registered labels.
    pub const KNOWN: &[&str] = &[KIND];
}

/// Core backend capabilities. Mini only has pinyin. Pinyin is a feature; this is only a convenience type for reading and writing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    Pinyin,
}

impl Capability {
    pub const ALL: [Capability; 1] = [Capability::Pinyin];

    pub fn feature_key(self) -> &'static str {
        match self {
            Capability::Pinyin => feature::PINYIN,
        }
    }
}

/// Reserved domain: `pinshuo.dev` and its subdomains.
pub const RESERVED_DOMAIN: &str = "pinshuo.dev";
/// Maximum value size in bytes.
pub const MAX_VALUE_BYTES: usize = 256;
/// Maximum number of characters in the name part of a key.
pub const MAX_NAME_CHARS: usize = 63;
/// Maximum number of characters in the prefix part of a key.
pub const MAX_PREFIX_CHARS: usize = 253;
/// Maximum total bytes of keys and values across the labels and annotations tables.
pub const MAX_TOTAL_BYTES: usize = 16 * 1024;

/// Severity of a validation issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Suggested fix; does not affect use (e.g. missing `engine_version`, unregistered `pinshuo.dev` key).
    Warn,
    /// Violates the spec; the backend fails.
    Error,
}

/// One validation issue. `key` is the related label or annotation key (empty if none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub level: Level,
    pub key: Option<String>,
    pub message: String,
}

impl Issue {
    fn error(key: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Error,
            key: key.map(str::to_string),
            message: message.into(),
        }
    }

    fn warn(key: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            level: Level::Warn,
            key: key.map(str::to_string),
            message: message.into(),
        }
    }
}

impl GetCapabilitiesResponse {
    /// A declaration with the current protocol version and no features.
    pub fn new(engine_id: impl Into<String>) -> Self {
        Self {
            protocol: Some(ProtocolVersion {
                major: ENGINE_PROTOCOL_MAJOR,
                minor: ENGINE_PROTOCOL_MINOR,
            }),
            engine_id: engine_id.into(),
            ..Self::default()
        }
    }

    pub fn with_engine_version(mut self, version: impl Into<String>) -> Self {
        self.engine_version = version.into();
        self
    }

    pub fn with_label(mut self, key: &str, value: impl Into<String>) -> Self {
        self.labels.insert(key.to_string(), value.into());
        self
    }

    pub fn with_annotation(mut self, key: &str, value: impl Into<String>) -> Self {
        self.annotations.insert(key.to_string(), value.into());
        self
    }

    /// Declares one feature; the revision is the current value in the registry. Unregistered keys are written with revision 1.
    pub fn with_feature(self, key: &str) -> Self {
        let revision = feature::revision_of(key).unwrap_or(1);
        self.with_annotation(key, revision.to_string())
    }

    /// Declares the feature only when the condition is true.
    pub fn with_feature_if(self, condition: bool, key: &str) -> Self {
        if condition {
            self.with_feature(key)
        } else {
            self
        }
    }

    /// Declares pinyin.
    pub fn with_capability(self, capability: Capability) -> Self {
        self.with_feature(capability.feature_key())
    }

    /// Protocol major version; a declaration without a version is treated as 0 (incompatible).
    pub fn protocol_major(&self) -> u32 {
        self.protocol.as_ref().map_or(0, |p| p.major)
    }

    pub fn protocol_minor(&self) -> u32 {
        self.protocol.as_ref().map_or(0, |p| p.minor)
    }

    /// The revision of this feature in the annotations. Missing, not a positive integer, or 0 all give `None`.
    pub fn feature_revision(&self, key: &str) -> Option<u32> {
        let revision: u32 = self.annotations.get(key)?.parse().ok()?;
        (revision > 0).then_some(revision)
    }

    /// The feature is declared and its revision is the one this implementation knows. The Gateway uses this to decide whether to use the feature.
    pub fn feature_enabled(&self, key: &str) -> bool {
        match (self.feature_revision(key), feature::revision_of(key)) {
            (Some(declared), Some(known)) => declared == known,
            _ => false,
        }
    }

    /// The declared core capabilities (pinyin), only those whose revision is known.
    pub fn capabilities(&self) -> Vec<Capability> {
        Capability::ALL
            .into_iter()
            .filter(|c| self.feature_enabled(c.feature_key()))
            .collect()
    }

    /// Checks the declaration against the spec. Returns an empty list when there are no problems.
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();

        match &self.protocol {
            None => issues.push(Issue::error(None, "missing protocol (protocol version)")),
            Some(p) if p.major == 0 => {
                issues.push(Issue::error(None, "protocol.major must not be 0"));
            }
            Some(_) => {}
        }
        if self.engine_id.trim().is_empty() {
            issues.push(Issue::error(None, "engine_id must not be empty"));
        }
        if self.engine_version.is_empty() {
            issues.push(Issue::warn(None, "engine_version is not filled in"));
        }

        let total: usize = self
            .labels
            .iter()
            .chain(self.annotations.iter())
            .map(|(k, v)| k.len() + v.len())
            .sum();
        if total > MAX_TOTAL_BYTES {
            issues.push(Issue::error(
                None,
                format!("labels and annotations total {total} bytes, over the limit of {MAX_TOTAL_BYTES}"),
            ));
        }

        for key in self.labels.keys() {
            check_key(key, &mut issues);
            if reserved(key) && !label::KNOWN.contains(&key.as_str()) {
                issues.push(Issue::warn(Some(key), "this label is not registered under pinshuo.dev; it may be misspelled"));
            }
        }
        for (key, value) in &self.labels {
            if value.len() > MAX_VALUE_BYTES {
                issues.push(Issue::error(Some(key), format!("value exceeds {MAX_VALUE_BYTES} bytes")));
            }
        }
        for (key, value) in &self.annotations {
            check_key(key, &mut issues);
            if value.len() > MAX_VALUE_BYTES {
                issues.push(Issue::error(Some(key), format!("value exceeds {MAX_VALUE_BYTES} bytes")));
            }
            if let Some(name) = key.strip_prefix("feature.pinshuo.dev/") {
                let _ = name;
                match feature::revision_of(key) {
                    None => issues.push(Issue::warn(
                        Some(key),
                        "this feature is not registered under feature.pinshuo.dev; it may be misspelled",
                    )),
                    Some(known) => match value.parse::<u32>() {
                        Ok(0) | Err(_) => issues.push(Issue::error(
                            Some(key),
                            format!("a feature's value must be a positive integer revision, got {value:?}"),
                        )),
                        Ok(declared) if declared != known => issues.push(Issue::warn(
                            Some(key),
                            format!("declared revision {declared} is not the {known} the Gateway knows; it will be ignored"),
                        )),
                        Ok(_) => {}
                    },
                }
            } else if key.starts_with("param.pinshuo.dev/") {
                // Parameter keys are registered per feature in features.md; here only the key syntax is checked.
            } else if reserved(key) {
                issues.push(Issue::warn(
                    Some(key),
                    "pinshuo.dev annotations should be under the feature. or param. subdomain",
                ));
            }
        }

        let has = |key: &str| self.feature_enabled(key);
        if !has(feature::PINYIN) {
            issues.push(Issue::error(None, "pinyin must be declared"));
        }
        let requires = [(feature::CANDIDATE_DEPTH, feature::PINYIN)];
        for (feature_key, needed) in requires {
            if has(feature_key) && !has(needed) {
                issues.push(Issue::error(
                    Some(feature_key),
                    format!("if it is declared, {needed} must also be declared"),
                ));
            }
        }
        issues
    }
}

fn reserved(key: &str) -> bool {
    match key.split_once('/') {
        Some((prefix, _)) => prefix == RESERVED_DOMAIN || prefix.ends_with(".pinshuo.dev"),
        None => false,
    }
}

fn check_key(key: &str, issues: &mut Vec<Issue>) {
    let Some((prefix, name)) = key.split_once('/') else {
        issues.push(Issue::error(Some(key), "key must have a domain prefix (prefix/name)"));
        return;
    };
    if name.contains('/') {
        issues.push(Issue::error(Some(key), "a key may contain only one /"));
        return;
    }
    if prefix.is_empty() || prefix.len() > MAX_PREFIX_CHARS || !is_dns_name(prefix) {
        issues.push(Issue::error(Some(key), "the prefix must be a lowercase domain name"));
    }
    if name.is_empty()
        || name.len() > MAX_NAME_CHARS
        || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        || !name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        || !name.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        issues.push(Issue::error(
            Some(key),
            "the name consists of lowercase letters, digits, - and ., starts and ends with a letter or digit, and is at most 63 characters",
        ));
    }
}

fn is_dns_name(prefix: &str) -> bool {
    prefix.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= MAX_NAME_CHARS
            && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn errors(r: &GetCapabilitiesResponse) -> Vec<Issue> {
        r.validate().into_iter().filter(|i| i.level == Level::Error).collect()
    }

    fn good() -> GetCapabilitiesResponse {
        GetCapabilitiesResponse::new("demo")
            .with_engine_version("1.0")
            .with_label(label::KIND, "ime")
            .with_capability(Capability::Pinyin)
    }

    #[test]
    fn a_minimal_declaration_is_valid() {
        assert_eq!(good().validate(), vec![]);
        assert_eq!(good().capabilities(), vec![Capability::Pinyin]);
        assert_eq!(good().protocol_major(), ENGINE_PROTOCOL_MAJOR);
    }

    #[test]
    fn unknown_keys_and_vendor_keys_are_not_errors() {
        let r = good()
            .with_annotation("vendor.example.com/anything", "x")
            .with_label("example.com/team", "a");
        assert_eq!(r.validate(), vec![]);
    }

    #[test]
    fn keys_without_a_prefix_are_errors() {
        let r = good().with_annotation("plain", "1");
        assert_eq!(errors(&r).len(), 1);
    }

    #[test]
    fn bad_key_syntax_is_reported() {
        for key in ["Example.com/x", "example.com/X", "example.com/-x", "a/b/c", "/x", "example.com/"] {
            assert_eq!(errors(&good().with_annotation(key, "1")).len(), 1, "{key}");
        }
    }

    #[test]
    fn feature_values_must_be_positive_integers() {
        for value in ["", "0", "-1", "yes", "1.0"] {
            let r = good().with_annotation(feature::CANDIDATE_DEPTH, value);
            assert!(!errors(&r).is_empty(), "{value}");
        }
    }

    #[test]
    fn an_unknown_revision_is_ignored_by_readers() {
        let r = good().with_annotation(feature::CANDIDATE_DEPTH, "2");
        assert!(!r.feature_enabled(feature::CANDIDATE_DEPTH));
        assert_eq!(r.feature_revision(feature::CANDIDATE_DEPTH), Some(2));
        assert_eq!(errors(&r), vec![]);
    }

    #[test]
    fn a_typo_under_the_reserved_domain_is_a_warning() {
        let r = good().with_annotation("feature.pinshuo.dev/vocabluary", "1");
        let issues = r.validate();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].level, Level::Warn);
    }

    #[test]
    fn dependent_features_need_their_capability() {
        let r = GetCapabilitiesResponse::new("demo")
            .with_engine_version("1.0")
            .with_label(label::KIND, "ime")
            .with_feature(feature::CANDIDATE_DEPTH);
        assert_eq!(errors(&r).len(), 2);
        assert_eq!(errors(&good().with_feature(feature::CANDIDATE_DEPTH)), vec![]);
    }

    #[test]
    fn speech_features_of_the_full_edition_are_not_registered() {
        let r = good().with_annotation("feature.pinshuo.dev/speech", "1");
        assert!(!r.feature_enabled("feature.pinshuo.dev/speech"));
        assert_eq!(r.validate().len(), 1);
    }

    #[test]
    fn a_declaration_needs_pinyin_and_an_id() {
        let r = GetCapabilitiesResponse::new("");
        assert_eq!(errors(&r).len(), 2);
    }

    #[test]
    fn a_declaration_without_protocol_is_incompatible() {
        let r = GetCapabilitiesResponse { engine_id: "x".into(), ..Default::default() };
        assert_eq!(r.protocol_major(), 0);
        assert!(!errors(&r).is_empty());
    }
}
