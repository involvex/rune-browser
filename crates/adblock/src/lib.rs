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

const EASYLIST_URL: &str = "https://easylist.to/easylist/easylist.txt";
const EASYPRIVACY_URL: &str = "https://easylist.to/easylist/easyprivacy.txt";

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

struct Inner {
    engine: Engine,
    extra_lists: Vec<FilterSource>,
    enabled: bool,
    cosmetic: bool,
    paused_hosts: HashSet<String>,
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
            g.paused_hosts = hosts.into_iter().map(|h| normalize_host(&h)).filter(|h| !h.is_empty()).collect();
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

/// Load cached EasyList / EasyPrivacy files from `dir`, if present.
pub fn load_cached_lists(dir: &Path) -> Vec<FilterSource> {
    let mut lists = Vec::new();
    for (id, name) in [("easylist", "easylist.txt"), ("easyprivacy", "easyprivacy.txt")] {
        let path = dir.join(name);
        if let Ok(text) = fs::read_to_string(&path)
            && !text.trim().is_empty()
        {
            lists.push(FilterSource::new(id, text));
        }
    }
    lists
}

/// Download EasyList and EasyPrivacy into `dir`. Failures leave existing files.
pub fn download_lists(dir: &Path) -> Result<Vec<FilterSource>, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut lists = Vec::new();
    for (id, name, url) in [
        ("easylist", "easylist.txt", EASYLIST_URL),
        ("easyprivacy", "easyprivacy.txt", EASYPRIVACY_URL),
    ] {
        match fetch_text(url) {
            Ok(text) if !text.trim().is_empty() => {
                let path = dir.join(name);
                let _ = fs::write(&path, &text);
                lists.push(FilterSource::new(id, text));
            }
            Ok(_) => {}
            Err(err) => {
                if lists.is_empty() {
                    return Err(err);
                }
            }
        }
    }
    if lists.is_empty() {
        Err("no filter lists downloaded".into())
    } else {
        Ok(lists)
    }
}

/// Refresh lists on a background thread and swap them into `blocker` when ready.
pub fn spawn_list_refresh(blocker: AdBlocker, dir: PathBuf) {
    thread::Builder::new()
        .name("adblock-refresh".into())
        .spawn(move || {
            if let Ok(lists) = download_lists(&dir) {
                blocker.replace_lists(lists);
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
    let hostport = hostport.rsplit_once('@').map(|(_, h)| h).unwrap_or(hostport);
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
    fn cosmetic_css_hides_starter_selectors() {
        let blocker = AdBlocker::with_starter();
        let css = blocker.cosmetic_css("https://example.com/");
        assert!(css.contains("display:none!important"), "{css}");
        assert!(css.contains("adsbygoogle") || css.contains("advertisement"), "{css}");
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
        assert_eq!(host_of("https://WWW.Example.COM:443/path"), "www.example.com");
        assert_eq!(host_of("http://localhost:3000/"), "localhost");
    }
}
