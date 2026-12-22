//! Declarative request rules compiled into ad-block filter sources.

use adblock::FilterSource;

use crate::manifest::{Manifest, RequestRule};
use crate::matches::url_matches;

/// Normalize a host suffix such as `ads.example` or `*.ads.example`.
pub fn normalize_rule_host(raw: &str) -> Result<String, String> {
    let mut host = raw.trim().to_ascii_lowercase();
    if host.is_empty() {
        return Err("Request-rule host is empty.".into());
    }
    if host.contains("://")
        || host.contains('/')
        || host.contains(':')
        || host.contains(char::is_whitespace)
        || host.contains('?')
        || host.contains('#')
    {
        return Err(format!("Invalid request-rule host: {raw}"));
    }
    if let Some(stripped) = host.strip_prefix("*.") {
        host = stripped.to_string();
    }
    host = host.trim_end_matches('.').to_string();
    if host.is_empty() || host.starts_with('.') || host.contains('*') {
        return Err(format!("Invalid request-rule host: {raw}"));
    }
    if !host
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
    {
        return Err(format!("Invalid request-rule host: {raw}"));
    }
    Ok(host)
}

pub fn validate_request_rules(rules: &[RequestRule]) -> Result<(), String> {
    for rule in rules {
        if rule.block.is_empty() && rule.allow.is_empty() {
            return Err("Each request rule needs a block or allow host.".into());
        }
        for pattern in &rule.matches {
            if pattern.trim().is_empty() {
                return Err("Request-rule match pattern is empty.".into());
            }
        }
        for host in rule.block.iter().chain(rule.allow.iter()) {
            normalize_rule_host(host)?;
        }
    }
    Ok(())
}

/// Compile enabled-extension rules into one extra filter list.
///
/// Page `matches` stay in the manifest for UI. Enforcement is global request
/// blocking, same as subscribed filter lists.
pub fn filter_source_for_rules(id: &str, rules: &[RequestRule]) -> Option<FilterSource> {
    let mut text = String::new();
    for rule in rules {
        for host in &rule.block {
            if let Ok(host) = normalize_rule_host(host) {
                text.push_str("||");
                text.push_str(&host);
                text.push_str("^\n");
            }
        }
        for host in &rule.allow {
            if let Ok(host) = normalize_rule_host(host) {
                text.push_str("@@||");
                text.push_str(&host);
                text.push_str("^\n");
            }
        }
    }
    if text.is_empty() {
        None
    } else {
        Some(FilterSource::new(format!("ext-{id}"), text))
    }
}

pub fn filter_source_for_manifest(id: &str, manifest: &Manifest) -> Option<FilterSource> {
    filter_source_for_rules(id, &manifest.request_rules)
}

/// True when `url` is in scope for any request rule. Empty matches mean all pages.
pub fn rules_apply_to_url(url: &str, rules: &[RequestRule]) -> bool {
    rules.iter().any(|rule| {
        rule.matches.is_empty() || rule.matches.iter().any(|pattern| url_matches(url, pattern))
    })
}

pub fn rule_count(rules: &[RequestRule]) -> usize {
    rules
        .iter()
        .map(|rule| rule.block.len() + rule.allow.len())
        .sum()
}

pub fn rules_summary(rules: &[RequestRule]) -> String {
    if rules.is_empty() {
        return "No request rules".into();
    }
    let mut block = Vec::new();
    let mut allow = Vec::new();
    for rule in rules {
        for host in &rule.block {
            if let Ok(host) = normalize_rule_host(host)
                && !block.iter().any(|item| item == &host)
            {
                block.push(host);
            }
        }
        for host in &rule.allow {
            if let Ok(host) = normalize_rule_host(host)
                && !allow.iter().any(|item| item == &host)
            {
                allow.push(host);
            }
        }
    }
    let mut parts = Vec::new();
    if !block.is_empty() {
        parts.push(format!("Block: {}", block.join(", ")));
    }
    if !allow.is_empty() {
        parts.push(format!("Allow: {}", allow.join(", ")));
    }
    if parts.is_empty() {
        "No request rules".into()
    } else {
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::parse_manifest;
    use adblock::AdBlocker;

    #[test]
    fn normalizes_wildcard_and_rejects_urls() {
        assert_eq!(normalize_rule_host("*.Ads.Example").unwrap(), "ads.example");
        assert_eq!(normalize_rule_host("ads.example").unwrap(), "ads.example");
        assert!(normalize_rule_host("https://ads.example").is_err());
        assert!(normalize_rule_host("ads.example/path").is_err());
        assert!(normalize_rule_host("ads.example:443").is_err());
        assert!(normalize_rule_host("").is_err());
        assert!(normalize_rule_host("ads example").is_err());
    }

    #[test]
    fn compiles_block_allow_and_empty_rules() {
        let manifest = parse_manifest(
            r#"{"name":"Rules","version":"1.0.0","request_rules":[{"block":["ads.rules.test"],"allow":["cdn.rules.test"]}]}"#,
        )
        .expect("manifest");
        let source = filter_source_for_manifest("ext-1", &manifest).expect("source");
        assert_eq!(source.id, "ext-ext-1");
        assert!(source.text.contains("||ads.rules.test^"));
        assert!(source.text.contains("@@||cdn.rules.test^"));
        assert!(filter_source_for_rules("ext-1", &[]).is_none());

        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(vec![source]);
        assert!(
            blocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://news.example/",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        assert_eq!(
            blocker.check_request(
                "https://cdn.rules.test/app.js",
                "https://news.example/",
                "script",
                "news.example",
            ),
            adblock::BlockDecision::Allow
        );
    }

    #[test]
    fn allow_exception_overrides_block() {
        let source = filter_source_for_rules(
            "ext-2",
            &[RequestRule {
                matches: Vec::new(),
                block: vec!["tracker.rules.test".into()],
                allow: vec!["tracker.rules.test".into()],
            }],
        )
        .unwrap();
        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(vec![source]);
        assert_eq!(
            blocker.check_request(
                "https://tracker.rules.test/x",
                "https://news.example/",
                "script",
                "news.example",
            ),
            adblock::BlockDecision::Allow
        );
    }
}
