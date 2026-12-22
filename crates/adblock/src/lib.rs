//! Ad and tracker blocking for Rune Browser.
//!
//! Wraps `adblock-rust` so callers stay `unsafe`-free. The engine is rebuilt
//! whenever filter lists change; request checks take a read lock.

#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::thread;

use adblock_engine::Engine;
use adblock_engine::lists::{FilterSet, ParseOptions};
use adblock_engine::request::Request;

/// Built-in EasyList-style rules used before any downloaded list is available.
pub const STARTER_RULES: &str = include_str!("../rules/starter.txt");

pub const EASYLIST_ID: &str = "easylist";
pub const EASYPRIVACY_ID: &str = "easyprivacy";
pub const EASYLIST_URL: &str = "https://easylist.to/easylist/easylist.txt";
pub const EASYPRIVACY_URL: &str = "https://easylist.to/easylist/easyprivacy.txt";
pub const MAX_CUSTOM_LISTS: usize = 24;

/// Outcome of a network request check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockDecision {
    Allow,
    Block { rule: Option<String> },
}

impl BlockDecision {
    pub fn is_block(&self) -> bool {
        matches!(self, Self::Block { .. })
    }
}

/// Caller-supplied scoped-rule check, consulted with `(request_url, source_url)`
/// after the enabled/paused gates and before the compiled filter engine. Return
/// `Some(Allow)` for an exception, `Some(Block)` for a block, `None` to fall
/// through to the filter lists. Extensions use this for match patterns ad-block
/// filter syntax cannot express (initiator scheme/path/exact host).
pub type ScopedChecker = Arc<dyn Fn(&str, &str) -> Option<BlockDecision> + Send + Sync>;

/// A named filter list that can be loaded into [`AdBlocker`].
#[derive(Clone, Debug)]
pub struct FilterSource {
    pub id: String,
    pub text: String,
}

impl FilterSource {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

/// A subscribed filter list that can be cached and compiled into [`AdBlocker`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterSubscription {
    pub id: String,
    pub title: String,
    pub url: String,
    pub enabled: bool,
    pub builtin: bool,
}

impl FilterSubscription {
    pub fn builtin(id: &str, title: &str, url: &str) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            url: url.into(),
            enabled: true,
            builtin: true,
        }
    }
}

/// Built-in EasyList and EasyPrivacy subscriptions.
pub fn default_subscriptions() -> Vec<FilterSubscription> {
    vec![
        FilterSubscription::builtin(EASYLIST_ID, "EasyList", EASYLIST_URL),
        FilterSubscription::builtin(EASYPRIVACY_ID, "EasyPrivacy", EASYPRIVACY_URL),
    ]
}

/// True when `url` is an `http` or `https` filter-list address.
pub fn is_http_list_url(url: &str) -> bool {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() > 8
        && !url.contains(char::is_whitespace)
}

/// Stable cache id for a custom list URL.
pub fn custom_list_id(url: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in url.trim().as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("custom-{hash:016x}")
}

/// Outcome of downloading subscribed lists into the cache directory.
#[derive(Clone, Debug, Default)]
pub struct RefreshReport {
    pub lists: Vec<FilterSource>,
    pub errors: Vec<(String, String)>,
}

struct Inner {
    engine: Engine,
    extra_lists: Vec<FilterSource>,
    enabled: bool,
    cosmetic: bool,
    paused_hosts: HashSet<String>,
    scoped_checker: Option<ScopedChecker>,
}

/// Thread-safe ad blocker used by the WebView request interceptor and the UI.
#[derive(Clone)]
pub struct AdBlocker {
    inner: Arc<RwLock<Inner>>,
}

impl Default for AdBlocker {
    fn default() -> Self {
        Self::with_starter()
    }
}

impl AdBlocker {
    /// Compile the bundled starter list. Safe to call before any network I/O.
    pub fn with_starter() -> Self {
        let extra_lists = Vec::new();
        let engine = compile_engine(&extra_lists);
        Self {
            inner: Arc::new(RwLock::new(Inner {
                engine,
                extra_lists,
                enabled: true,
                cosmetic: true,
                paused_hosts: HashSet::new(),
                scoped_checker: None,
            })),
        }
    }

    pub fn enabled(&self) -> bool {
        self.inner.read().map(|g| g.enabled).unwrap_or(true)
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut g) = self.inner.write() {
            g.enabled = enabled;
        }
    }

    pub fn cosmetic_enabled(&self) -> bool {
        self.inner.read().map(|g| g.cosmetic).unwrap_or(true)
    }

    pub fn set_cosmetic_enabled(&self, enabled: bool) {
        if let Ok(mut g) = self.inner.write() {
            g.cosmetic = enabled;
        }
    }

    pub fn paused_hosts(&self) -> HashSet<String> {
        self.inner
            .read()
            .map(|g| g.paused_hosts.clone())
            .unwrap_or_default()
    }

    pub fn is_paused(&self, host: &str) -> bool {
        let host = normalize_host(host);
        self.inner
            .read()
            .map(|g| host_paused(&g.paused_hosts, &host))
            .unwrap_or(false)
    }

    pub fn set_paused(&self, host: &str, paused: bool) {
        let host = normalize_host(host);
        if host.is_empty() {
            return;
        }
        if let Ok(mut g) = self.inner.write() {
            if paused {
                g.paused_hosts.insert(host);
            } else {
                g.paused_hosts.remove(&host);
            }
        }
    }

    pub fn set_paused_hosts(&self, hosts: impl IntoIterator<Item = String>) {
        if let Ok(mut g) = self.inner.write() {
            g.paused_hosts = hosts
                .into_iter()
                .map(|h| normalize_host(&h))
                .filter(|h| !h.is_empty())
                .collect();
        }
    }

    /// Install (or clear, with `None`) the scoped-rule checker consulted by
    /// [`Self::check_request`] before the compiled filter engine.
    pub fn set_scoped_checker(&self, checker: Option<ScopedChecker>) {
        if let Ok(mut g) = self.inner.write() {
            g.scoped_checker = checker;
        }
    }

    /// Replace extra lists (beyond the starter list) and rebuild the engine.
    pub fn replace_lists(&self, lists: Vec<FilterSource>) {
        if let Ok(mut g) = self.inner.write() {
            g.engine = compile_engine(&lists);
            g.extra_lists = lists;
        }
    }

    /// Check whether `url` requested from `source_url` should be blocked.
    pub fn check_request(
        &self,
        url: &str,
        source_url: &str,
        resource_type: &str,
        first_party_host: &str,
    ) -> BlockDecision {
        let Ok(guard) = self.inner.read() else {
            return BlockDecision::Allow;
        };
        if !guard.enabled {
            return BlockDecision::Allow;
        }
        let page_host = if first_party_host.trim().is_empty() {
            host_of(source_url)
        } else {
            normalize_host(first_party_host)
        };
        if host_paused(&guard.paused_hosts, &page_host) {
            return BlockDecision::Allow;
        }
        if let Some(checker) = &guard.scoped_checker
            && let Some(decision) = checker(url, source_url)
        {
            return decision;
        }
        let request_type = map_resource_type(resource_type);
        let Ok(request) = Request::new(url, source_url, request_type, "get") else {
            return BlockDecision::Allow;
        };
        let result = guard.engine.check_network_request(&request);
        if result.should_block() {
            BlockDecision::Block {
                rule: result.filter.as_ref().map(|f| format!("{f:?}")),
            }
        } else {
            BlockDecision::Allow
        }
    }

    /// CSS that hides cosmetic matches for `url`. Empty when blocking is off.
    pub fn cosmetic_css(&self, url: &str) -> String {
        let Ok(guard) = self.inner.read() else {
            return String::new();
        };
        if !guard.enabled || !guard.cosmetic {
            return String::new();
        }
        let host = host_of(url);
        if host_paused(&guard.paused_hosts, &host) {
            return String::new();
        }
        let resources = guard.engine.url_cosmetic_resources(url);
        if resources.hide_selectors.is_empty() {
            return String::new();
        }
        let mut css = String::new();
        for selector in &resources.hide_selectors {
            if selector.is_empty() || selector.contains('{') {
                continue;
            }
            css.push_str(selector);
            css.push_str("{display:none!important;}");
        }
        css
    }

    /// JavaScript that injects [`Self::cosmetic_css`] into the current document.
    pub fn cosmetic_script(&self, url: &str) -> String {
        let css = self.cosmetic_css(url);
        if css.is_empty() {
            return String::new();
        }
        format!(
            "(function(){{try{{var id='rune-adblock-css';var s=document.getElementById(id);if(!s){{s=document.createElement('style');s.id=id;(document.documentElement||document.head).appendChild(s);}}s.textContent={};}}catch(e){{}}}})();",
            json_string(&css)
        )
    }
}

pub fn cache_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.txt"))
}

/// Last-modified time of a cached list, in milliseconds since Unix epoch.
pub fn cache_updated_ms(dir: &Path, id: &str) -> Option<u64> {
    let modified = fs::metadata(cache_path(dir, id)).ok()?.modified().ok()?;
    modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

/// Load cached files for enabled subscriptions from `dir`.
pub fn load_cached_subscriptions(
    dir: &Path,
    subscriptions: &[FilterSubscription],
) -> Vec<FilterSource> {
    let mut lists = Vec::new();
    for sub in subscriptions.iter().filter(|s| s.enabled) {
        let path = cache_path(dir, &sub.id);
        if let Ok(text) = fs::read_to_string(&path)
            && !text.trim().is_empty()
        {
            lists.push(FilterSource::new(sub.id.clone(), text));
        }
    }
    lists
}

/// Load cached EasyList / EasyPrivacy files from `dir`, if present.
pub fn load_cached_lists(dir: &Path) -> Vec<FilterSource> {
    load_cached_subscriptions(dir, &default_subscriptions())
}

/// Download enabled subscriptions into `dir`. Failures keep any existing cache.
pub fn download_subscriptions(dir: &Path, subscriptions: &[FilterSubscription]) -> RefreshReport {
    let mut errors = Vec::new();
    if let Err(err) = fs::create_dir_all(dir) {
        errors.push(("cache".into(), err.to_string()));
    }
    for sub in subscriptions.iter().filter(|s| s.enabled) {
        if !is_http_list_url(&sub.url) {
            errors.push((sub.id.clone(), "list URL must be http or https".into()));
            continue;
        }
        match fetch_text(&sub.url) {
            Ok(text) if !text.trim().is_empty() => {
                let path = cache_path(dir, &sub.id);
                if let Err(err) = fs::write(&path, &text) {
                    errors.push((sub.id.clone(), err.to_string()));
                }
            }
            Ok(_) => errors.push((sub.id.clone(), "downloaded list was empty".into())),
            Err(err) => errors.push((sub.id.clone(), err)),
        }
    }
    RefreshReport {
        lists: load_cached_subscriptions(dir, subscriptions),
        errors,
    }
}

/// Download EasyList and EasyPrivacy into `dir`. Failures leave existing files.
pub fn download_lists(dir: &Path) -> Result<Vec<FilterSource>, String> {
    let report = download_subscriptions(dir, &default_subscriptions());
    if report.lists.is_empty() {
        Err(report
            .errors
            .first()
            .map(|(_, err)| err.clone())
            .unwrap_or_else(|| "no filter lists downloaded".into()))
    } else {
        Ok(report.lists)
    }
}

/// Refresh lists on a background thread and swap them into `blocker` when ready.
pub fn spawn_list_refresh(blocker: AdBlocker, dir: PathBuf) {
    thread::Builder::new()
        .name("adblock-refresh".into())
        .spawn(move || {
            let report = download_subscriptions(&dir, &default_subscriptions());
            if !report.lists.is_empty() {
                blocker.replace_lists(report.lists);
            }
        })
        .ok();
}

/// App-data directory for cached filter lists.
pub fn default_cache_dir() -> PathBuf {
    cache_root().join("rune-browser").join("adblock")
}

fn cache_root() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local);
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache");
    }
    std::env::temp_dir()
}

fn fetch_text(url: &str) -> Result<String, String> {
    ureq::get(url)
        .set("User-Agent", "RuneBrowser/0.1")
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

fn compile_engine(extra: &[FilterSource]) -> Engine {
    let mut set = FilterSet::new(false);
    set.add_filter_list(STARTER_RULES.to_string(), ParseOptions::default());
    for list in extra {
        set.add_filter_list(list.text.clone(), ParseOptions::default());
    }
    Engine::new_with_filter_set(set)
}

/// Map WebView2 / generic resource kinds onto adblock-rust request types.
pub fn map_resource_type(kind: &str) -> &'static str {
    match kind.to_ascii_lowercase().as_str() {
        "document" | "main_frame" | "mainframe" => "document",
        "subdocument" | "sub_frame" | "iframe" => "subdocument",
        "stylesheet" | "css" => "stylesheet",
        "script" => "script",
        "image" | "imageset" => "image",
        "font" => "font",
        "media" | "video" | "audio" => "media",
        "xhr" | "xmlhttprequest" | "fetch" | "xml_http_request" => "xmlhttprequest",
        "websocket" => "websocket",
        "ping" | "beacon" | "csp_report" => "ping",
        "other" => "other",
        _ => "other",
    }
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let hostport = rest.split(['/', '?', '#']).next().unwrap_or("");
    let hostport = hostport
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(hostport);
    let host = if let Some(stripped) = hostport.strip_prefix('[') {
        stripped.split(']').next().unwrap_or(stripped)
    } else {
        hostport.split(':').next().unwrap_or(hostport)
    };
    normalize_host(host)
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn host_paused(paused: &HashSet<String>, host: &str) -> bool {
    if host.is_empty() {
        return false;
    }
    if paused.contains(host) {
        return true;
    }
    paused.iter().any(|p| host.ends_with(&format!(".{p}")))
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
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
    fn starter_blocks_known_ad_host() {
        let blocker = AdBlocker::with_starter();
        let decision = blocker.check_request(
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://example.com/article",
            "script",
            "example.com",
        );
        assert!(decision.is_block(), "{decision:?}");
    }

    #[test]
    fn first_party_page_is_not_blocked() {
        let blocker = AdBlocker::with_starter();
        let decision = blocker.check_request(
            "https://example.com/",
            "https://example.com/",
            "document",
            "example.com",
        );
        assert_eq!(decision, BlockDecision::Allow);
    }

    #[test]
    fn paused_host_bypasses_blocking() {
        let blocker = AdBlocker::with_starter();
        blocker.set_paused("example.com", true);
        let decision = blocker.check_request(
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://www.example.com/watch",
            "script",
            "www.example.com",
        );
        assert_eq!(decision, BlockDecision::Allow);
        blocker.set_paused("example.com", false);
        let decision = blocker.check_request(
            "https://googleads.g.doubleclick.net/pagead/id",
            "https://www.example.com/watch",
            "script",
            "www.example.com",
        );
        assert!(decision.is_block());
    }

    #[test]
    fn global_toggle_disables_blocking() {
        let blocker = AdBlocker::with_starter();
        blocker.set_enabled(false);
        let decision = blocker.check_request(
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://news.example/story",
            "script",
            "news.example",
        );
        assert_eq!(decision, BlockDecision::Allow);
    }

    #[test]
    fn scoped_checker_precedes_lists_and_clears() {
        let blocker = AdBlocker::with_starter();
        let blocked_url = "https://ads.scoped.test/pixel";
        let source = "https://news.example/story";
        assert!(
            !blocker
                .check_request(blocked_url, source, "image", "news.example")
                .is_block()
        );

        blocker.set_scoped_checker(Some(Arc::new(|url: &str, source: &str| {
            if url == "https://ads.scoped.test/pixel" && source == "https://news.example/story" {
                Some(BlockDecision::Block {
                    rule: Some("scoped:test".into()),
                })
            } else {
                None
            }
        })));
        assert!(
            blocker
                .check_request(blocked_url, source, "image", "news.example")
                .is_block()
        );
        assert!(
            !blocker
                .check_request(
                    blocked_url,
                    "https://shop.example/",
                    "image",
                    "shop.example"
                )
                .is_block()
        );

        // An Allow from the checker overrides a starter-list block.
        blocker.set_scoped_checker(Some(Arc::new(|_url: &str, _source: &str| {
            Some(BlockDecision::Allow)
        })));
        assert_eq!(
            blocker.check_request(
                "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
                source,
                "script",
                "news.example",
            ),
            BlockDecision::Allow
        );

        // Paused hosts still bypass the checker.
        blocker.set_paused("news.example", true);
        blocker.set_scoped_checker(Some(Arc::new(|_url: &str, _source: &str| {
            Some(BlockDecision::Block { rule: None })
        })));
        assert!(
            !blocker
                .check_request(blocked_url, source, "image", "news.example")
                .is_block()
        );
        blocker.set_paused("news.example", false);

        blocker.set_scoped_checker(None);
        assert!(
            !blocker
                .check_request(blocked_url, source, "image", "news.example")
                .is_block()
        );
        assert!(
            blocker
                .check_request(
                    "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
                    source,
                    "script",
                    "news.example",
                )
                .is_block()
        );
    }

    #[test]
    fn cosmetic_css_hides_starter_selectors() {
        let blocker = AdBlocker::with_starter();
        let css = blocker.cosmetic_css("https://example.com/");
        assert!(css.contains("display:none!important"), "{css}");
        assert!(
            css.contains("adsbygoogle") || css.contains("advertisement"),
            "{css}"
        );
    }

    #[test]
    fn cosmetic_toggle_and_pause_clear_css() {
        let blocker = AdBlocker::with_starter();
        blocker.set_cosmetic_enabled(false);
        assert!(blocker.cosmetic_css("https://example.com/").is_empty());
        blocker.set_cosmetic_enabled(true);
        blocker.set_paused("example.com", true);
        assert!(blocker.cosmetic_css("https://example.com/page").is_empty());
    }

    #[test]
    fn maps_webview_resource_kinds() {
        assert_eq!(map_resource_type("XML_HTTP_REQUEST"), "xmlhttprequest");
        assert_eq!(map_resource_type("Fetch"), "xmlhttprequest");
        assert_eq!(map_resource_type("script"), "script");
        assert_eq!(map_resource_type("MEDIA"), "media");
        assert_eq!(map_resource_type("document"), "document");
    }

    #[test]
    fn host_of_strips_scheme_and_port() {
        assert_eq!(
            host_of("https://WWW.Example.COM:443/path"),
            "www.example.com"
        );
        assert_eq!(host_of("http://localhost:3000/"), "localhost");
    }

    #[test]
    fn custom_list_url_and_id_are_stable() {
        assert!(is_http_list_url("https://example.com/list.txt"));
        assert!(is_http_list_url("http://filters.local/ads.txt"));
        assert!(!is_http_list_url("file:///tmp/list.txt"));
        assert!(!is_http_list_url("https://example.com/list .txt"));
        assert_eq!(
            custom_list_id("https://example.com/list.txt"),
            custom_list_id("https://example.com/list.txt")
        );
        assert_ne!(
            custom_list_id("https://example.com/a.txt"),
            custom_list_id("https://example.com/b.txt")
        );
    }

    #[test]
    fn cached_custom_list_blocks_and_disabled_lists_are_skipped() {
        let dir = std::env::temp_dir().join(format!(
            "rune-adblock-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("cache dir");
        let custom = FilterSubscription {
            id: custom_list_id("https://filters.example/custom.txt"),
            title: "Custom".into(),
            url: "https://filters.example/custom.txt".into(),
            enabled: true,
            builtin: false,
        };
        fs::write(cache_path(&dir, &custom.id), "||ads.custom.test^\n").expect("write cache");
        fs::write(cache_path(&dir, EASYLIST_ID), "||ads.easylist.test^\n").expect("write easylist");

        let enabled = vec![
            FilterSubscription::builtin(EASYLIST_ID, "EasyList", EASYLIST_URL),
            custom.clone(),
        ];
        let loaded = load_cached_subscriptions(&dir, &enabled);
        assert_eq!(loaded.len(), 2);

        let blocker = AdBlocker::with_starter();
        blocker.replace_lists(loaded);
        assert!(
            blocker
                .check_request(
                    "https://ads.custom.test/pixel",
                    "https://news.example/",
                    "image",
                    "news.example",
                )
                .is_block()
        );

        let mut disabled = enabled;
        disabled[0].enabled = false;
        let loaded = load_cached_subscriptions(&dir, &disabled);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, custom.id);
        let _ = fs::remove_dir_all(&dir);
    }
}
