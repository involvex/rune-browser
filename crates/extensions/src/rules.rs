//! Declarative request rules compiled into ad-block filter sources.
//!
//! Patterns ad-block syntax can express exactly (global, and `*://*.host/*`
//! as `$domain=host`) compile to filter lines. Everything else — a specific
//! scheme, a specific path, or an exact host — is enforced at request-check
//! time by [`scoped_checker`], which matches the full initiator URL.

use std::sync::Arc;

use adblock::{BlockDecision, FilterSource, ScopedChecker, host_of};

use crate::manifest::{Manifest, RequestRule};
use crate::matches::url_matches;

/// How a request rule applies to the initiator page (for summaries).
#[derive(Clone, Debug, PartialEq, Eq)]
enum RuleScope {
    /// Empty matches or an all-pages pattern. Compiles without `$domain=`.
    Global,
    /// Wildcard-host patterns compiled to `$domain=` filters.
    Domains(Vec<String>),
    /// Patterns enforced at request-check time; kept as written.
    Patterns(Vec<String>),
}

/// How one match pattern is enforced.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PatternClass {
    Global,
    /// `*://*.suffix/*` shape: exact as `$domain=suffix`.
    Domain(String),
    /// Scheme, path, or exact-host detail: runtime-checked against the initiator URL.
    Precise,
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
/// Empty `matches` and all-pages patterns stay global (`||host^`).
/// `*://*.host/*`-shaped patterns compile to `$domain=host`. Patterns with a
/// specific scheme, path, or exact host produce no lines here; they are
/// enforced by [`scoped_checker`] instead.
pub fn filter_source_for_rules(id: &str, rules: &[RequestRule]) -> Option<FilterSource> {
    let mut lines = Vec::new();
    for rule in rules {
        let Some(scope) = filter_scope(&rule.matches) else {
            continue;
        };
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
        // filter_scope never yields Patterns; precise rules are runtime-enforced.
        RuleScope::Patterns(_) => {}
    }
}

/// Scope for filter lines: `Global`, or `$domain=` suffixes from `*.host`
/// patterns with any scheme and any path. `None` when every pattern needs
/// runtime enforcement (specific scheme, path, or exact host).
fn filter_scope(matches: &[String]) -> Option<RuleScope> {
    if matches.is_empty() {
        return Some(RuleScope::Global);
    }
    let mut domains = Vec::new();
    for pattern in matches {
        match classify_pattern(pattern) {
            PatternClass::Global => return Some(RuleScope::Global),
            PatternClass::Domain(suffix) => {
                if !domains.iter().any(|item| item == &suffix) {
                    domains.push(suffix);
                }
            }
            PatternClass::Precise => {}
        }
    }
    if domains.is_empty() {
        None
    } else {
        Some(RuleScope::Domains(domains))
    }
}

/// Summary scope for one rule. A precise pattern anywhere makes the rule
/// `Patterns` so the display shows the patterns as written.
fn rule_scope(matches: &[String]) -> RuleScope {
    if matches.is_empty() {
        return RuleScope::Global;
    }
    let mut domains = Vec::new();
    let mut patterns = Vec::new();
    for pattern in matches {
        match classify_pattern(pattern) {
            PatternClass::Global => return RuleScope::Global,
            PatternClass::Domain(suffix) => {
                if !domains.iter().any(|item| item == &suffix) {
                    domains.push(suffix);
                }
            }
            PatternClass::Precise => {
                let pattern = pattern.trim().to_string();
                if !patterns.iter().any(|item| item == &pattern) {
                    patterns.push(pattern);
                }
            }
        }
    }
    if patterns.is_empty() {
        if domains.is_empty() {
            RuleScope::Global
        } else {
            RuleScope::Domains(domains)
        }
    } else {
        patterns.extend(domains.iter().map(|suffix| format!("*://*.{suffix}/*")));
        RuleScope::Patterns(patterns)
    }
}

/// Classify one content-script-style match pattern by how it must be enforced.
///
/// Only an all-schemes, all-paths, wildcard-host pattern is exact as a
/// `$domain=` filter. `$domain=` also matches subdomains, so an exact host
/// (`example.com`, not `*.example.com`) is already runtime territory.
fn classify_pattern(pattern: &str) -> PatternClass {
    let pattern = pattern.trim();
    if pattern.is_empty() || pattern == "<all_urls>" || pattern == "*" {
        return PatternClass::Global;
    }
    if !pattern.contains("://") {
        let host = pattern.trim_end_matches('.').to_ascii_lowercase();
        if let Some(suffix) = host.strip_prefix("*.")
            && valid_scope_host(suffix)
        {
            return PatternClass::Domain(suffix.to_string());
        }
        return PatternClass::Precise;
    }
    let Some((scheme_pat, rest)) = pattern.split_once("://") else {
        return PatternClass::Precise;
    };
    let (host_pat, path_pat) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/*".into()),
    };
    let any_path = path_pat == "/*" || path_pat == "/";
    let host = host_pat.trim().trim_end_matches('.').to_ascii_lowercase();
    if host == "*" && scheme_pat == "*" && any_path {
        return PatternClass::Global;
    }
    if scheme_pat == "*"
        && any_path
        && let Some(suffix) = host.strip_prefix("*.")
        && valid_scope_host(suffix)
    {
        return PatternClass::Domain(suffix.to_string());
    }
    PatternClass::Precise
}

fn valid_scope_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('.')
        && !host.contains('*')
        && host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

/// The subset of `rules` that filter lines cannot express exactly: per rule,
/// only its precise patterns, with block/allow hosts normalized. Rules a
/// global pattern dominates contribute nothing.
pub fn precise_request_rules(rules: &[RequestRule]) -> Vec<RequestRule> {
    let mut out = Vec::new();
    for rule in rules {
        if rule.matches.is_empty()
            || rule
                .matches
                .iter()
                .any(|pattern| classify_pattern(pattern) == PatternClass::Global)
        {
            continue;
        }
        let matches: Vec<String> = rule
            .matches
            .iter()
            .filter(|pattern| classify_pattern(pattern) == PatternClass::Precise)
            .map(|pattern| pattern.trim().to_string())
            .collect();
        if matches.is_empty() {
            continue;
        }
        let hosts = |list: &[String]| -> Vec<String> {
            list.iter()
                .filter_map(|host| normalize_rule_host(host).ok())
                .collect()
        };
        out.push(RequestRule {
            matches,
            block: hosts(&rule.block),
            allow: hosts(&rule.allow),
        });
    }
    out
}

/// Checker for the precise subset of `rules`, for
/// [`adblock::AdBlocker::set_scoped_checker`]. `None` when nothing needs
/// runtime enforcement. An applicable allow wins over an applicable block,
/// mirroring `@@` exception precedence.
pub fn scoped_checker(rules: &[RequestRule]) -> Option<ScopedChecker> {
    let precise = precise_request_rules(rules);
    if precise.is_empty() {
        return None;
    }
    Some(Arc::new(move |url: &str, source_url: &str| {
        scoped_decision(&precise, url, source_url)
    }))
}

fn scoped_decision(rules: &[RequestRule], url: &str, source_url: &str) -> Option<BlockDecision> {
    let request_host = host_of(url);
    if request_host.is_empty() {
        return None;
    }
    let applies = |rule: &RequestRule, hosts: &[String]| {
        hosts
            .iter()
            .any(|host| rule_host_matches(&request_host, host))
            && (rule.matches.is_empty()
                || rule
                    .matches
                    .iter()
                    .any(|pattern| url_matches(source_url, pattern)))
    };
    if rules.iter().any(|rule| applies(rule, &rule.allow)) {
        return Some(BlockDecision::Allow);
    }
    if rules.iter().any(|rule| applies(rule, &rule.block)) {
        return Some(BlockDecision::Block {
            rule: Some("extension request_rule".into()),
        });
    }
    None
}

/// `||host^` request-side semantics: the host itself or a subdomain.
fn rule_host_matches(request_host: &str, rule_host: &str) -> bool {
    request_host == rule_host || request_host.ends_with(&format!(".{rule_host}"))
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
        // Mixed scopes display as patterns; `*.host` domains render in pattern form.
        _ => {
            let mut patterns = scope_patterns(left);
            for pattern in scope_patterns(right) {
                if !patterns.iter().any(|item| item == &pattern) {
                    patterns.push(pattern);
                }
            }
            RuleScope::Patterns(patterns)
        }
    }
}

fn scope_patterns(scope: &RuleScope) -> Vec<String> {
    match scope {
        RuleScope::Global => Vec::new(),
        RuleScope::Domains(domains) => domains
            .iter()
            .map(|suffix| format!("*://*.{suffix}/*"))
            .collect(),
        RuleScope::Patterns(patterns) => patterns.clone(),
    }
}

fn format_summary_hosts(hosts: &[(String, RuleScope)]) -> String {
    hosts
        .iter()
        .map(|(host, scope)| match scope {
            RuleScope::Global => host.clone(),
            RuleScope::Domains(domains) => format!("{host} (on {})", domains.join(", ")),
            RuleScope::Patterns(patterns) => format!("{host} (on {})", patterns.join(", ")),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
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
        // Any-scheme wildcard-host patterns are exact as `$domain=` filters.
        let source = filter_source_for_rules(
            "ext-3",
            &[RequestRule {
                matches: vec!["*://*.news.example/*".into()],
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

        let bare = filter_source_for_rules(
            "ext-3",
            &[RequestRule {
                matches: vec!["*.news.example".into()],
                block: vec!["ads.rules.test".into()],
                allow: Vec::new(),
            }],
        )
        .unwrap();
        assert!(bare.text.contains("||ads.rules.test^$domain=news.example"));

        // A specific scheme is not filter-expressible: no lines, runtime instead.
        let precise = precise_request_rules(&[RequestRule {
            matches: vec!["https://news.example/*".into()],
            block: vec!["ads.rules.test".into()],
            allow: Vec::new(),
        }]);
        assert_eq!(precise.len(), 1);
        assert_eq!(precise[0].matches, vec!["https://news.example/*"]);
        assert!(
            filter_source_for_rules(
                "ext-3",
                &[RequestRule {
                    matches: vec!["https://news.example/*".into()],
                    block: vec!["ads.rules.test".into()],
                    allow: Vec::new(),
                }],
            )
            .is_none()
        );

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
    fn precise_block_honors_scheme_path_and_exact_host() {
        let rules = vec![RequestRule {
            matches: vec!["https://news.example/story*".into()],
            block: vec!["ads.rules.test".into()],
            allow: Vec::new(),
        }];
        let blocker = AdBlocker::with_starter();
        blocker.set_scoped_checker(scoped_checker(&rules));
        let blocked = |source: &str, host: &str| {
            blocker.check_request("https://ads.rules.test/pixel", source, "image", host)
        };
        assert!(blocked("https://news.example/story", "news.example").is_block());
        assert!(blocked("https://news.example/story/1", "news.example").is_block());
        // Scheme mismatch.
        assert_eq!(
            blocked("http://news.example/story", "news.example"),
            adblock::BlockDecision::Allow
        );
        // Path mismatch.
        assert_eq!(
            blocked("https://news.example/other", "news.example"),
            adblock::BlockDecision::Allow
        );
        // Exact host: a subdomain page does not match (unlike `$domain=`).
        assert_eq!(
            blocked("https://www.news.example/story", "www.news.example"),
            adblock::BlockDecision::Allow
        );
        // Unrelated page.
        assert_eq!(
            blocked("https://shop.example/", "shop.example"),
            adblock::BlockDecision::Allow
        );
    }

    #[test]
    fn precise_block_matches_request_subdomains_and_bare_host_any_scheme() {
        let rules = vec![RequestRule {
            matches: vec!["news.example".into()],
            block: vec!["ads.example".into()],
            allow: Vec::new(),
        }];
        let blocker = AdBlocker::with_starter();
        blocker.set_scoped_checker(scoped_checker(&rules));
        // Bare host pattern: any scheme/path, exact page host.
        assert!(
            blocker
                .check_request(
                    "https://cdn.ads.example/pixel",
                    "http://news.example/",
                    "image",
                    "news.example"
                )
                .is_block()
        );
        assert!(
            !blocker
                .check_request(
                    "https://cdn.ads.example/pixel",
                    "http://www.news.example/",
                    "image",
                    "www.news.example"
                )
                .is_block()
        );
        // Request host must be the blocked host or a subdomain of it.
        assert!(
            !blocker
                .check_request(
                    "https://badads.example/pixel",
                    "http://news.example/",
                    "image",
                    "news.example"
                )
                .is_block()
        );
        assert!(
            !blocker
                .check_request(
                    "https://ads.example.evil.test/pixel",
                    "http://news.example/",
                    "image",
                    "news.example"
                )
                .is_block()
        );
    }

    #[test]
    fn global_pattern_dominates_precise_patterns() {
        let rules = vec![RequestRule {
            matches: vec!["https://news.example/story*".into(), "<all_urls>".into()],
            block: vec!["ads.rules.test".into()],
            allow: Vec::new(),
        }];
        assert!(precise_request_rules(&rules).is_empty());
        assert!(scoped_checker(&rules).is_none());
        let source = filter_source_for_rules("ext-7", &rules).unwrap();
        assert!(source.text.contains("||ads.rules.test^"));
        assert!(!source.text.contains("$domain="));
    }

    #[test]
    fn wildcard_host_specific_scheme_is_precise() {
        let rules = vec![RequestRule {
            matches: vec!["https://*/*".into()],
            block: vec!["tracker.rules.test".into()],
            allow: Vec::new(),
        }];
        assert_eq!(precise_request_rules(&rules).len(), 1);
        let blocker = AdBlocker::with_starter();
        blocker.set_scoped_checker(scoped_checker(&rules));
        assert!(
            blocker
                .check_request(
                    "https://tracker.rules.test/x",
                    "https://shop.example/",
                    "script",
                    "shop.example"
                )
                .is_block()
        );
        assert!(
            !blocker
                .check_request(
                    "https://tracker.rules.test/x",
                    "http://shop.example/",
                    "script",
                    "shop.example"
                )
                .is_block()
        );
    }

    #[test]
    fn scoped_allow_only_excuses_on_its_page() {
        let rules = vec![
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
        ];
        let source = filter_source_for_rules("ext-5", &rules).unwrap();
        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(vec![source]);
        blocker.set_scoped_checker(scoped_checker(&rules));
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
            summary.contains("ads.example (on https://news.example/*)"),
            "{summary}"
        );
        assert!(
            summary.contains("cdn.example (on https://news.example/*)"),
            "{summary}"
        );

        let domain_summary = rules_summary(&[RequestRule {
            matches: vec!["*://*.news.example/*".into()],
            block: vec!["ads.example".into()],
            allow: Vec::new(),
        }]);
        assert!(
            domain_summary.contains("ads.example (on news.example)"),
            "{domain_summary}"
        );
    }
}
