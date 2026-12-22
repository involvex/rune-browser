//! Declarative request rules compiled into ad-block filter sources.

use adblock::FilterSource;

use crate::manifest::{Manifest, RequestRule};
use crate::matches::url_matches;

/// How a request rule applies to the initiator page.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RuleScope {
    /// Empty matches or an all-pages pattern. Compiles without `$domain=`.
    Global,
    /// Hosts taken from match patterns. Scheme and path detail degrade to host.
    Domains(Vec<String>),
}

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
/// Empty `matches` and all-pages patterns stay global (`||host^`). Host-scoped
/// patterns compile to `$domain=` so blocking applies on that initiator page
/// and its subdomains. Scheme and path in a match pattern degrade to the host.
pub fn filter_source_for_rules(id: &str, rules: &[RequestRule]) -> Option<FilterSource> {
    let mut lines = Vec::new();
    for rule in rules {
        let scope = rule_scope(&rule.matches);
        for host in &rule.block {
            if let Ok(host) = normalize_rule_host(host) {
                push_rule_lines(&mut lines, &host, false, &scope);
            }
        }
        for host in &rule.allow {
            if let Ok(host) = normalize_rule_host(host) {
                push_rule_lines(&mut lines, &host, true, &scope);
            }
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(FilterSource::new(
            format!("ext-{id}"),
            lines.join("\n") + "\n",
        ))
    }
}

fn push_rule_lines(lines: &mut Vec<String>, host: &str, allow: bool, scope: &RuleScope) {
    let prefix = if allow { "@@||" } else { "||" };
    match scope {
        RuleScope::Global => {
            let line = format!("{prefix}{host}^");
            if !lines.iter().any(|item| item == &line) {
                lines.push(line);
            }
        }
        RuleScope::Domains(domains) => {
            for domain in domains {
                let line = format!("{prefix}{host}^$domain={domain}");
                if !lines.iter().any(|item| item == &line) {
                    lines.push(line);
                }
            }
        }
    }
}

fn rule_scope(matches: &[String]) -> RuleScope {
    if matches.is_empty() {
        return RuleScope::Global;
    }
    let mut domains = Vec::new();
    for pattern in matches {
        match pattern_scope(pattern) {
            RuleScope::Global => return RuleScope::Global,
            RuleScope::Domains(hosts) => {
                for host in hosts {
                    if !domains.iter().any(|item| item == &host) {
                        domains.push(host);
                    }
                }
            }
        }
    }
    if domains.is_empty() {
        RuleScope::Global
    } else {
        RuleScope::Domains(domains)
    }
}

/// Map one content-script-style match pattern onto a domain scope.
///
/// Path and scheme are ignored. Patterns that cannot yield a host are treated
/// as global so existing manifests keep loading.
fn pattern_scope(pattern: &str) -> RuleScope {
    let pattern = pattern.trim();
    if pattern.is_empty()
        || pattern == "<all_urls>"
        || pattern == "*"
        || pattern == "*://*/*"
        || pattern == "https://*/*"
        || pattern == "http://*/*"
    {
        return RuleScope::Global;
    }
    let host_pat = if let Some((_, rest)) = pattern.split_once("://") {
        rest.split('/').next().unwrap_or(rest)
    } else {
        pattern.split('/').next().unwrap_or(pattern)
    };
    let host = host_pat.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("*.").unwrap_or(&host);
    if host.is_empty() || host == "*" {
        return RuleScope::Global;
    }
    if !host
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
        || host.starts_with('.')
        || host.contains('*')
    {
        return RuleScope::Global;
    }
    RuleScope::Domains(vec![host.to_string()])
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
        let scope = rule_scope(&rule.matches);
        for host in &rule.block {
            if let Ok(host) = normalize_rule_host(host) {
                merge_summary_host(&mut block, host, &scope);
            }
        }
        for host in &rule.allow {
            if let Ok(host) = normalize_rule_host(host) {
                merge_summary_host(&mut allow, host, &scope);
            }
        }
    }
    let mut parts = Vec::new();
    if !block.is_empty() {
        parts.push(format!("Block: {}", format_summary_hosts(&block)));
    }
    if !allow.is_empty() {
        parts.push(format!("Allow: {}", format_summary_hosts(&allow)));
    }
    if parts.is_empty() {
        "No request rules".into()
    } else {
        parts.join(" · ")
    }
}

fn merge_summary_host(list: &mut Vec<(String, RuleScope)>, host: String, scope: &RuleScope) {
    if let Some((_, existing)) = list.iter_mut().find(|(item, _)| item == &host) {
        *existing = union_scope(existing, scope);
        return;
    }
    list.push((host, scope.clone()));
}

fn union_scope(left: &RuleScope, right: &RuleScope) -> RuleScope {
    match (left, right) {
        (RuleScope::Global, _) | (_, RuleScope::Global) => RuleScope::Global,
        (RuleScope::Domains(a), RuleScope::Domains(b)) => {
            let mut domains = a.clone();
            for host in b {
                if !domains.iter().any(|item| item == host) {
                    domains.push(host.clone());
                }
            }
            RuleScope::Domains(domains)
        }
    }
}

fn format_summary_hosts(hosts: &[(String, RuleScope)]) -> String {
    hosts
        .iter()
        .map(|(host, scope)| match scope {
            RuleScope::Global => host.clone(),
            RuleScope::Domains(domains) => format!("{host} (on {})", domains.join(", ")),
        })
        .collect::<Vec<_>>()
        .join(", ")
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

    #[test]
    fn scoped_matches_compile_to_domain_filters() {
        let source = filter_source_for_rules(
            "ext-3",
            &[RequestRule {
                matches: vec!["https://news.example/*".into()],
                block: vec!["ads.rules.test".into()],
                allow: vec!["cdn.rules.test".into()],
            }],
        )
        .unwrap();
        assert!(
            source
                .text
                .contains("||ads.rules.test^$domain=news.example")
        );
        assert!(
            source
                .text
                .contains("@@||cdn.rules.test^$domain=news.example")
        );
        assert!(!source.text.contains("||ads.rules.test^\n"));

        let global = filter_source_for_rules(
            "ext-3",
            &[RequestRule {
                matches: vec!["<all_urls>".into()],
                block: vec!["ads.rules.test".into()],
                allow: Vec::new(),
            }],
        )
        .unwrap();
        assert!(global.text.contains("||ads.rules.test^"));
        assert!(!global.text.contains("$domain="));
    }

    #[test]
    fn scoped_block_applies_on_matching_page_and_subdomain() {
        let source = filter_source_for_rules(
            "ext-4",
            &[RequestRule {
                matches: vec!["https://news.example/story*".into()],
                block: vec!["ads.rules.test".into()],
                allow: Vec::new(),
            }],
        )
        .unwrap();
        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(vec![source]);
        assert!(
            blocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://news.example/story",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        assert!(
            blocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://www.news.example/story",
                    "image",
                    "www.news.example",
                )
                .is_block()
        );
        assert_eq!(
            blocker.check_request(
                "https://ads.rules.test/pixel",
                "https://shop.example/",
                "image",
                "shop.example",
            ),
            adblock::BlockDecision::Allow
        );
    }

    #[test]
    fn scoped_allow_only_excuses_on_its_page() {
        let source = filter_source_for_rules(
            "ext-5",
            &[
                RequestRule {
                    matches: Vec::new(),
                    block: vec!["tracker.rules.test".into()],
                    allow: Vec::new(),
                },
                RequestRule {
                    matches: vec!["https://news.example/*".into()],
                    block: Vec::new(),
                    allow: vec!["tracker.rules.test".into()],
                },
            ],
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
        assert!(
            blocker
                .check_request(
                    "https://tracker.rules.test/x",
                    "https://shop.example/",
                    "script",
                    "shop.example",
                )
                .is_block()
        );
    }

    #[test]
    fn empty_matches_still_block_everywhere() {
        let source = filter_source_for_rules(
            "ext-6",
            &[RequestRule {
                matches: Vec::new(),
                block: vec!["ads.rules.test".into()],
                allow: Vec::new(),
            }],
        )
        .unwrap();
        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(vec![source]);
        assert!(
            blocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://shop.example/",
                    "image",
                    "shop.example",
                )
                .is_block()
        );
    }

    #[test]
    fn summary_notes_scoped_hosts() {
        let summary = rules_summary(&[RequestRule {
            matches: vec!["https://news.example/*".into()],
            block: vec!["ads.example".into()],
            allow: vec!["cdn.example".into()],
        }]);
        assert!(
            summary.contains("ads.example (on news.example)"),
            "{summary}"
        );
        assert!(
            summary.contains("cdn.example (on news.example)"),
            "{summary}"
        );
    }
}
