//! Disk-backed browser profile: settings, open tabs, history, bookmarks, downloads, and filter lists.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const PROFILE_FILE: &str = "profile.json";
pub const MAX_HISTORY: usize = 1_000;
pub const MAX_DOWNLOADS: usize = 100;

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
    pub downloads: Vec<DownloadEntry>,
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

/// One recent download recorded for the in-app shelf.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: u64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub status: DownloadStatus,
    #[serde(default)]
    pub finished_at_ms: u64,
}

/// Persisted download status. In-progress and paused rows become interrupted on load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    InProgress,
    Paused,
    #[default]
    Completed,
    Interrupted,
}

impl DownloadStatus {
    pub fn from_engine(status: engine::DownloadStatus) -> Self {
        match status {
            engine::DownloadStatus::InProgress => Self::InProgress,
            engine::DownloadStatus::Paused => Self::Paused,
            engine::DownloadStatus::Completed => Self::Completed,
            engine::DownloadStatus::Interrupted => Self::Interrupted,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::InProgress => "Downloading",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Interrupted => "Interrupted",
        }
    }

    fn is_active(self) -> bool {
        matches!(self, Self::InProgress | Self::Paused)
    }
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

/// Default page zoom, stored as a percent of 100.
pub const ZOOM_PRESETS: [u16; 6] = [50, 75, 100, 125, 150, 200];
pub const ZOOM_LABELS: [&str; 6] = ["50%", "75%", "100%", "125%", "150%", "200%"];

pub fn clamp_zoom(percent: u16) -> u16 {
    percent.clamp(50, 200)
}

pub fn zoom_index(percent: u16) -> usize {
    let percent = clamp_zoom(percent);
    ZOOM_PRESETS
        .iter()
        .position(|preset| *preset == percent)
        .unwrap_or(2)
}

pub fn zoom_from_index(index: usize) -> u16 {
    ZOOM_PRESETS.get(index).copied().unwrap_or(100)
}

/// Root font-size preset applied as a percent of the page default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontSizeChoice {
    VerySmall,
    Small,
    #[default]
    Medium,
    Large,
    VeryLarge,
}

impl FontSizeChoice {
    pub const LABELS: [&'static str; 5] = ["Very small", "Small", "Medium", "Large", "Very large"];

    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::VerySmall,
            1 => Self::Small,
            3 => Self::Large,
            4 => Self::VeryLarge,
            _ => Self::Medium,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::VerySmall => 0,
            Self::Small => 1,
            Self::Medium => 2,
            Self::Large => 3,
            Self::VeryLarge => 4,
        }
    }

    pub fn percent(self) -> u16 {
        match self {
            Self::VerySmall => 80,
            Self::Small => 90,
            Self::Medium => 100,
            Self::Large => 110,
            Self::VeryLarge => 125,
        }
    }
}

/// How often enabled filter lists refresh in the background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterRefreshInterval {
    #[default]
    Manual,
    Daily,
    Weekly,
    Monthly,
}

impl FilterRefreshInterval {
    pub const LABELS: [&'static str; 4] = ["Manual", "Daily", "Weekly", "Monthly"];

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Daily,
            2 => Self::Weekly,
            3 => Self::Monthly,
            _ => Self::Manual,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Manual => 0,
            Self::Daily => 1,
            Self::Weekly => 2,
            Self::Monthly => 3,
        }
    }

    pub fn hours(self) -> Option<u64> {
        match self {
            Self::Manual => None,
            Self::Daily => Some(24),
            Self::Weekly => Some(24 * 7),
            Self::Monthly => Some(24 * 30),
        }
    }
}

/// WebView2 tracking-prevention level. Default Balanced matches the runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackingPreventionLevel {
    None,
    Basic,
    #[default]
    Balanced,
    Strict,
}

impl TrackingPreventionLevel {
    pub const LABELS: [&'static str; 4] = ["None", "Basic", "Balanced", "Strict"];

    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::None,
            1 => Self::Basic,
            3 => Self::Strict,
            _ => Self::Balanced,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::None => 0,
            Self::Basic => 1,
            Self::Balanced => 2,
            Self::Strict => 3,
        }
    }

    pub fn to_engine(self) -> engine::TrackingPreventionLevel {
        match self {
            Self::None => engine::TrackingPreventionLevel::None,
            Self::Basic => engine::TrackingPreventionLevel::Basic,
            Self::Balanced => engine::TrackingPreventionLevel::Balanced,
            Self::Strict => engine::TrackingPreventionLevel::Strict,
        }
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
    #[serde(default = "default_zoom")]
    pub default_zoom_percent: u16,
    #[serde(default)]
    pub font_size: FontSizeChoice,
    #[serde(default)]
    pub https_only: bool,
    #[serde(default)]
    pub block_popups: bool,
    #[serde(default)]
    pub filter_refresh_interval: FilterRefreshInterval,
    #[serde(default)]
    pub downloads_dir: String,
    #[serde(default)]
    pub ask_download_save_as: bool,
    #[serde(default)]
    pub tracking_prevention_level: TrackingPreventionLevel,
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
            default_zoom_percent: default_zoom(),
            font_size: FontSizeChoice::Medium,
            https_only: false,
            block_popups: false,
            filter_refresh_interval: FilterRefreshInterval::Manual,
            downloads_dir: String::new(),
            ask_download_save_as: false,
            tracking_prevention_level: TrackingPreventionLevel::Balanced,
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

fn default_zoom() -> u16 {
    100
}

/// Pretty-print a profile the same way [`save_profile`] writes `profile.json`.
pub fn export_profile_json(profile: &Profile) -> Result<String, String> {
    serde_json::to_string_pretty(profile).map_err(|e| e.to_string())
}

/// Parse an exported profile. Invalid JSON is rejected. Filter lists are
/// normalized and an invalid search template falls back to DuckDuckGo.
pub fn import_profile_json(text: &str) -> Result<Profile, String> {
    let mut profile: Profile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    profile.filter_lists = normalize_filter_lists(profile.filter_lists);
    if !valid_search_template(&profile.settings.search_engine_url) {
        profile.settings.search_engine_url = default_search();
        profile.settings.search_preset = SearchEnginePreset::DuckDuckGo;
    }
    profile.settings.default_zoom_percent = clamp_zoom(profile.settings.default_zoom_percent);
    profile.downloads = normalize_downloads(profile.downloads);
    Ok(profile)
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

/// Keep the newest downloads and turn leftover in-progress or paused rows into interrupted.
pub fn normalize_downloads(mut downloads: Vec<DownloadEntry>) -> Vec<DownloadEntry> {
    for entry in &mut downloads {
        if entry.status.is_active() {
            entry.status = DownloadStatus::Interrupted;
            if entry.finished_at_ms == 0 {
                entry.finished_at_ms = now_ms();
            }
        }
    }
    if downloads.len() > MAX_DOWNLOADS {
        let skip = downloads.len() - MAX_DOWNLOADS;
        downloads.drain(..skip);
    }
    downloads
}

pub fn download_file_name(path: &str) -> String {
    engine::download_file_name(path)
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
                default_zoom_percent: 125,
                font_size: FontSizeChoice::Large,
                https_only: true,
                block_popups: true,
                filter_refresh_interval: FilterRefreshInterval::Daily,
                downloads_dir: r"C:\Downloads\Rune".into(),
                ask_download_save_as: true,
                tracking_prevention_level: TrackingPreventionLevel::Strict,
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
            downloads: vec![DownloadEntry {
                id: 1,
                url: "https://example.com/report.pdf".into(),
                path: r"C:\Downloads\report.pdf".into(),
                status: DownloadStatus::Completed,
                finished_at_ms: 12,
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
        assert_eq!(parsed.settings.default_zoom_percent, 100);
        assert_eq!(parsed.settings.font_size, FontSizeChoice::Medium);
        assert!(!parsed.settings.https_only);
        assert!(!parsed.settings.block_popups);
        assert_eq!(
            parsed.settings.filter_refresh_interval,
            FilterRefreshInterval::Manual
        );
        assert!(parsed.settings.downloads_dir.is_empty());
        assert!(!parsed.settings.ask_download_save_as);
        assert_eq!(
            parsed.settings.tracking_prevention_level,
            TrackingPreventionLevel::Balanced
        );
        assert!(parsed.extensions.is_empty());
        assert!(parsed.downloads.is_empty());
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

    #[test]
    fn zoom_clamp_and_presets() {
        assert_eq!(clamp_zoom(10), 50);
        assert_eq!(clamp_zoom(100), 100);
        assert_eq!(clamp_zoom(250), 200);
        assert_eq!(zoom_from_index(0), 50);
        assert_eq!(zoom_from_index(2), 100);
        assert_eq!(zoom_index(125), 3);
        assert_eq!(zoom_index(90), 2);
        assert_eq!(FontSizeChoice::VerySmall.percent(), 80);
        assert_eq!(FontSizeChoice::VeryLarge.percent(), 125);
        assert_eq!(FilterRefreshInterval::Manual.hours(), None);
        assert_eq!(FilterRefreshInterval::Daily.hours(), Some(24));
        assert_eq!(FilterRefreshInterval::Weekly.hours(), Some(168));
        assert_eq!(FilterRefreshInterval::Monthly.hours(), Some(720));
        assert_eq!(
            TrackingPreventionLevel::from_index(0),
            TrackingPreventionLevel::None
        );
        assert_eq!(
            TrackingPreventionLevel::from_index(2),
            TrackingPreventionLevel::Balanced
        );
        assert_eq!(TrackingPreventionLevel::Strict.index(), 3);
        assert_eq!(
            TrackingPreventionLevel::default(),
            TrackingPreventionLevel::Balanced
        );
    }

    #[test]
    fn export_import_roundtrip_and_rejects_invalid_json() {
        let profile = Profile {
            settings: StoredSettings {
                homepage: "https://example.com".into(),
                default_zoom_percent: 150,
                https_only: true,
                ..StoredSettings::default()
            },
            ..Profile::default()
        };
        let json = export_profile_json(&profile).expect("export");
        let imported = import_profile_json(&json).expect("import");
        assert_eq!(imported.settings.homepage, "https://example.com");
        assert_eq!(imported.settings.default_zoom_percent, 150);
        assert!(imported.settings.https_only);

        assert!(import_profile_json("{not json").is_err());

        let legacy = r#"{"settings":{"homepage":"https://legacy.example","search_engine_url":"https://duckduckgo.com/?q={}","adblock_enabled":true,"block_cosmetic":true}}"#;
        let parsed = import_profile_json(legacy).expect("legacy import");
        assert_eq!(parsed.settings.homepage, "https://legacy.example");
        assert_eq!(parsed.settings.default_zoom_percent, 100);
        assert_eq!(parsed.settings.font_size, FontSizeChoice::Medium);
        assert!(!parsed.settings.https_only);
        assert!(parsed.settings.downloads_dir.is_empty());
        assert!(!parsed.settings.ask_download_save_as);
        assert_eq!(
            parsed.settings.tracking_prevention_level,
            TrackingPreventionLevel::Balanced
        );
        assert!(parsed.downloads.is_empty());

        let bad_search = r#"{"settings":{"search_engine_url":"not-a-template"}}"#;
        let parsed = import_profile_json(bad_search).expect("bad search");
        assert_eq!(parsed.settings.search_engine_url, crate::DEFAULT_SEARCH);
        assert_eq!(
            parsed.settings.search_preset,
            SearchEnginePreset::DuckDuckGo
        );
    }

    #[test]
    fn normalize_downloads_interrupts_in_progress_and_caps() {
        let mut downloads = vec![DownloadEntry {
            id: 1,
            url: "https://example.com/a.bin".into(),
            path: r"C:\Downloads\a.bin".into(),
            status: DownloadStatus::InProgress,
            finished_at_ms: 0,
        }];
        for id in 2..=(MAX_DOWNLOADS as u64 + 2) {
            downloads.push(DownloadEntry {
                id,
                url: format!("https://example.com/{id}.bin"),
                path: format!(r"C:\Downloads\{id}.bin"),
                status: DownloadStatus::Completed,
                finished_at_ms: id,
            });
        }
        let normalized = normalize_downloads(downloads);
        assert_eq!(normalized.len(), MAX_DOWNLOADS);
        assert_eq!(normalized[0].id, 3);
        assert!(
            normalized
                .iter()
                .all(|entry| entry.status != DownloadStatus::InProgress)
        );
        assert_eq!(download_file_name(r"C:\Downloads\report.pdf"), "report.pdf");

        let paused = normalize_downloads(vec![DownloadEntry {
            id: 9,
            url: "https://example.com/paused.bin".into(),
            path: r"C:\Downloads\paused.bin".into(),
            status: DownloadStatus::Paused,
            finished_at_ms: 0,
        }]);
        assert_eq!(paused[0].status, DownloadStatus::Interrupted);
        assert_ne!(paused[0].finished_at_ms, 0);

        let legacy = r#"{"downloads":[{"id":1,"url":"https://example.com/a.bin","path":"C:\\Downloads\\a.bin","status":"in_progress","finished_at_ms":0}]}"#;
        let parsed: Profile = serde_json::from_str(legacy).expect("legacy downloads");
        assert_eq!(parsed.downloads[0].status, DownloadStatus::InProgress);
        let paused_json = r#"{"downloads":[{"id":2,"status":"paused"}]}"#;
        let parsed: Profile = serde_json::from_str(paused_json).expect("paused downloads");
        assert_eq!(parsed.downloads[0].status, DownloadStatus::Paused);
    }
}
