//! Match patterns for content-script injection.

use adblock::host_of;

/// True when `url` matches any pattern in `patterns`.
pub fn url_matches_any(url: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| url_matches(url, pattern))
}

/// Chrome-like match against a page URL.
///
/// Supported forms: `<all_urls>`, `*://*/*`, `https://example.com/*`,
/// `https://*.example.com/path`, and a bare host such as `example.com`.
pub fn url_matches(url: &str, pattern: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return false;
    }
    let Some(page) = PageUrl::parse(url) else {
        return false;
    };
    if pattern == "<all_urls>" {
        return page.scheme == "http" || page.scheme == "https";
    }
    if !pattern.contains("://") {
        return host_matches(&page.host, pattern);
    }
    let Some((scheme_pat, rest)) = pattern.split_once("://") else {
        return false;
    };
    if scheme_pat != "*" && scheme_pat != page.scheme {
        return false;
    }
    let (host_pat, path_pat) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/*".into()),
    };
    host_matches(&page.host, host_pat) && path_matches(&page.path, &path_pat)
}

struct PageUrl {
    scheme: String,
    host: String,
    path: String,
}

impl PageUrl {
    fn parse(url: &str) -> Option<Self> {
        let url = url.trim();
        let (scheme, rest) = url.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let host = host_of(url);
        if host.is_empty() {
            return None;
        }
        let path = rest
            .split_once('/')
            .map(|(_, path)| {
                let path = path.split(['?', '#']).next().unwrap_or(path);
                format!("/{path}")
            })
            .unwrap_or_else(|| "/".into());
        Some(Self { scheme, host, path })
    }
}

fn host_matches(host: &str, pattern: &str) -> bool {
    let pattern = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    if pattern == "*" {
        return true;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    host == pattern
}

fn path_matches(path: &str, pattern: &str) -> bool {
    if pattern.is_empty() || pattern == "/" || pattern == "/*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return path.starts_with(prefix);
    }
    path == pattern
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
mod tests {
    use super::*;

    #[test]
    fn all_urls_and_scheme_host_path() {
        assert!(url_matches("https://example.com/docs", "<all_urls>"));
        assert!(url_matches("http://example.com/", "<all_urls>"));
        assert!(!url_matches("about:blank", "<all_urls>"));
        assert!(url_matches(
            "https://example.com/watch",
            "https://example.com/*"
        ));
        assert!(!url_matches(
            "http://example.com/watch",
            "https://example.com/*"
        ));
        assert!(url_matches(
            "https://www.example.com/a",
            "https://*.example.com/*"
        ));
        assert!(url_matches(
            "https://example.com/a",
            "https://*.example.com/*"
        ));
        assert!(!url_matches(
            "https://other.test/a",
            "https://*.example.com/*"
        ));
        assert!(url_matches("https://example.com/docs/api", "example.com"));
        assert!(url_matches(
            "https://example.com/docs/api",
            "https://example.com/docs*"
        ));
        assert!(!url_matches(
            "https://example.com/blog",
            "https://example.com/docs*"
        ));
    }
}
