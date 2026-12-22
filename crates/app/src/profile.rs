//! Disk-backed browser profile: settings, open tabs, history, bookmarks, and filter lists.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const PROFILE_FILE: &str = "profile.json";
pub const MAX_HISTORY: usize = 1_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub settings: StoredSettings,
    #[serde(default)]
    pub session: StoredSession,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub filter_lists: Vec<StoredFilterList>,
    #[serde(default)]
    pub extensions: Vec<StoredExtension>,
}

/// Installed content-script extension recorded in `profile.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub enabled: bool,
    pub install_path: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub source_hash: Option<String>,
    /// `Rune`, `Chrome MV2`, or `Chrome MV3` (empty on legacy profiles).
    #[serde(default)]
    pub manifest_origin: String,
    /// Unsupported Chrome-manifest parts that were not loaded.
    #[serde(default)]
    pub load_warnings: Vec<String>,
}

/// Chrome palette. `system` follows the OS appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

/// What to open when the desktop app starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupBehavior {
    #[default]
    RestoreTabs,
    Homepage,
}

impl StartupBehavior {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Homepage,
            _ => Self::RestoreTabs,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::RestoreTabs => 0,
            Self::Homepage => 1,
        }
    }
}

/// What a newly opened tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewTabBehavior {
    #[default]
    NewTabPage,
    Homepage,
}

impl NewTabBehavior {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Homepage,
            _ => Self::NewTabPage,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::NewTabPage => 0,
            Self::Homepage => 1,
        }
    }
}

/// Named search engines. `search_engine_url` stays the applied `{}` template.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEnginePreset {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
    Brave,
    Custom,
}

impl SearchEnginePreset {
    pub const LABELS: [&'static str; 5] = ["DuckDuckGo", "Google", "Bing", "Brave", "Custom"];

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Google,
            2 => Self::Bing,
            3 => Self::Brave,
            4 => Self::Custom,
            _ => Self::DuckDuckGo,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::DuckDuckGo => 0,
            Self::Google => 1,
            Self::Bing => 2,
            Self::Brave => 3,
            Self::Custom => 4,
        }
    }

    pub fn template(self) -> Option<&'static str> {
        match self {
            Self::DuckDuckGo => Some(crate::DEFAULT_SEARCH),
            Self::Google => Some("https://www.google.com/search?q={}"),
            Self::Bing => Some("https://www.bing.com/search?q={}"),
            Self::Brave => Some("https://search.brave.com/search?q={}"),
            Self::Custom => None,
        }
    }

    pub fn from_template(url: &str) -> Self {
        let url = url.trim();
        for preset in [Self::DuckDuckGo, Self::Google, Self::Bing, Self::Brave] {
            if preset.template() == Some(url) {
                return preset;
            }
        }
        Self::Custom
    }
}

/// `{}` query template that `normalize_input` can apply.
pub fn valid_search_template(template: &str) -> bool {
    let template = template.trim();
    if template.is_empty() || !template.contains("{}") {
        return false;
    }
    let lower = template.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSettings {
    #[serde(default = "default_home")]
    pub homepage: String,
    #[serde(default = "default_search")]
    pub search_engine_url: String,
    #[serde(default = "default_true")]
    pub adblock_enabled: bool,
    #[serde(default)]
    pub paused_hosts: Vec<String>,
    #[serde(default = "default_true")]
    pub block_cosmetic: bool,
    #[serde(default)]
    pub theme: ThemeChoice,
    #[serde(default)]
    pub startup_behavior: StartupBehavior,
    #[serde(default)]
    pub new_tab_behavior: NewTabBehavior,
    #[serde(default)]
    pub search_preset: SearchEnginePreset,
}

impl Default for StoredSettings {
    fn default() -> Self {
        Self {
            homepage: default_home(),
            search_engine_url: default_search(),
            adblock_enabled: true,
            paused_hosts: Vec::new(),
            block_cosmetic: true,
            theme: ThemeChoice::System,
            startup_behavior: StartupBehavior::RestoreTabs,
            new_tab_behavior: NewTabBehavior::NewTabPage,
            search_preset: SearchEnginePreset::DuckDuckGo,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSession {
    #[serde(default)]
    pub active: usize,
    #[serde(default)]
    pub tabs: Vec<StoredTab>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTab {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub created_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFilterList {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub builtin: bool,
}

impl StoredFilterList {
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

pub fn default_filter_lists() -> Vec<StoredFilterList> {
    vec![
        StoredFilterList::builtin(adblock::EASYLIST_ID, "EasyList", adblock::EASYLIST_URL),
        StoredFilterList::builtin(
            adblock::EASYPRIVACY_ID,
            "EasyPrivacy",
            adblock::EASYPRIVACY_URL,
        ),
    ]
}

/// Keep built-in lists present and drop duplicate custom URLs.
pub fn normalize_filter_lists(lists: Vec<StoredFilterList>) -> Vec<StoredFilterList> {
    let mut out = default_filter_lists();
    for builtin in &mut out {
        if let Some(saved) = lists.iter().find(|item| item.id == builtin.id) {
            builtin.enabled = saved.enabled;
        }
    }
    for item in lists {
        if item.builtin || out.iter().any(|existing| existing.id == item.id) {
            continue;
        }
        if !adblock::is_http_list_url(&item.url) {
            continue;
        }
        if out
            .iter()
            .any(|existing| existing.url.eq_ignore_ascii_case(item.url.trim()))
        {
            continue;
        }
        if out.iter().filter(|existing| !existing.builtin).count() >= adblock::MAX_CUSTOM_LISTS {
            break;
        }
        out.push(StoredFilterList {
            id: if item.id.trim().is_empty() {
                adblock::custom_list_id(&item.url)
            } else {
                item.id
            },
            title: if item.title.trim().is_empty() {
                adblock::host_of(&item.url)
            } else {
                item.title
            },
            url: item.url.trim().to_string(),
            enabled: item.enabled,
            builtin: false,
        });
    }
    out
}

fn default_home() -> String {
    crate::DEFAULT_HOME.into()
}

fn default_search() -> String {
    crate::DEFAULT_SEARCH.into()
}

fn default_true() -> bool {
    true
}

/// Machine-local profile folder (`%LOCALAPPDATA%\rune-browser` on Windows).
pub fn default_profile_dir() -> PathBuf {
    if let Some(dirs) = rune::dirs::AppDirs::new("rune-browser") {
        return dirs.state().to_path_buf();
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("rune-browser");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("rune-browser");
    }
    std::env::temp_dir().join("rune-browser")
}

pub fn profile_path(dir: &Path) -> PathBuf {
    dir.join(PROFILE_FILE)
}

pub fn load_profile(dir: &Path) -> Option<Profile> {
    let text = fs::read_to_string(profile_path(dir)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_profile(dir: &Path, profile: &Profile) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = profile_path(dir);
    let tmp = dir.join("profile.json.tmp");
    let text = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_recordable_url(url: &str) -> bool {
    let url = url.trim();
    !url.is_empty() && url != "about:blank" && !url.starts_with("about:")
}

pub fn matches_query(title: &str, url: &str, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let needle = query.to_ascii_lowercase();
    title.to_ascii_lowercase().contains(&needle) || url.to_ascii_lowercase().contains(&needle)
}

pub fn format_visited(visited_at_ms: u64, now_ms: u64) -> String {
    let delta = now_ms.saturating_sub(visited_at_ms) / 1000;
    if delta < 45 {
        return "Just now".into();
    }
    if delta < 90 {
        return "1 minute ago".into();
    }
    if delta < 3600 {
        return format!("{} minutes ago", delta / 60);
    }
    if delta < 5400 {
        return "1 hour ago".into();
    }
    if delta < 86_400 {
        return format!("{} hours ago", delta / 3600);
    }
    if delta < 172_800 {
        return "Yesterday".into();
    }
    format!("{} days ago", delta / 86_400)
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
    fn profile_roundtrip() {
        let dir = std::env::temp_dir().join(format!("rune-browser-profile-{}", now_ms()));
        let profile = Profile {
            settings: StoredSettings {
                homepage: "https://example.com".into(),
                search_engine_url: crate::DEFAULT_SEARCH.into(),
                adblock_enabled: false,
                paused_hosts: vec!["news.example".into()],
                block_cosmetic: false,
                theme: ThemeChoice::Dark,
                startup_behavior: StartupBehavior::Homepage,
                new_tab_behavior: NewTabBehavior::Homepage,
                search_preset: SearchEnginePreset::Custom,
            },
            session: StoredSession {
                active: 1,
                tabs: vec![
                    StoredTab {
                        url: "https://example.com".into(),
                        title: "Example".into(),
                    },
                    StoredTab {
                        url: String::new(),
                        title: "New tab".into(),
                    },
                ],
            },
            history: vec![HistoryEntry {
                url: "https://example.com".into(),
                title: "Example".into(),
                visited_at_ms: 10,
            }],
            bookmarks: vec![Bookmark {
                url: "https://example.com".into(),
                title: "Example".into(),
                created_at_ms: 11,
            }],
            filter_lists: default_filter_lists(),
            extensions: Vec::new(),
        };
        save_profile(&dir, &profile).expect("save");
        let loaded = load_profile(&dir).expect("load");
        assert_eq!(loaded, profile);
        let legacy = r#"{"settings":{"homepage":"https://example.com","search_engine_url":"https://duckduckgo.com/?q={}","adblock_enabled":true,"block_cosmetic":true}}"#;
        let parsed: Profile = serde_json::from_str(legacy).expect("legacy profile");
        assert_eq!(parsed.settings.theme, ThemeChoice::System);
        assert_eq!(
            parsed.settings.startup_behavior,
            StartupBehavior::RestoreTabs
        );
        assert_eq!(parsed.settings.new_tab_behavior, NewTabBehavior::NewTabPage);
        assert_eq!(
            parsed.settings.search_preset,
            SearchEnginePreset::DuckDuckGo
        );
        assert!(parsed.extensions.is_empty());
        let legacy_ext = r#"{"extensions":[{"id":"ext-1","name":"Hello","version":"1.0.0","install_path":"C:\\ext"}]}"#;
        let parsed_ext: Profile = serde_json::from_str(legacy_ext).expect("legacy extension");
        assert_eq!(parsed_ext.extensions.len(), 1);
        assert!(parsed_ext.extensions[0].source_hash.is_none());
        assert!(parsed_ext.extensions[0].manifest_origin.is_empty());
        assert!(parsed_ext.extensions[0].load_warnings.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_template_validation() {
        assert!(valid_search_template("https://duckduckgo.com/?q={}"));
        assert!(valid_search_template("  http://localhost/?q={}  "));
        assert!(!valid_search_template("https://example.com/search"));
        assert!(!valid_search_template("file:///tmp/?q={}"));
        assert!(!valid_search_template(""));
        assert_eq!(
            SearchEnginePreset::from_template(crate::DEFAULT_SEARCH),
            SearchEnginePreset::DuckDuckGo
        );
        assert_eq!(
            SearchEnginePreset::from_template("https://www.google.com/search?q={}"),
            SearchEnginePreset::Google
        );
        assert_eq!(
            SearchEnginePreset::from_template("https://search.example/?q={}"),
            SearchEnginePreset::Custom
        );
    }
}
