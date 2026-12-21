//! Disk-backed browser profile: settings, open tabs, history, and bookmarks.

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
}

impl Default for StoredSettings {
    fn default() -> Self {
        Self {
            homepage: default_home(),
            search_engine_url: default_search(),
            adblock_enabled: true,
            paused_hosts: Vec::new(),
            block_cosmetic: true,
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
        return PathBuf::from(home).join(".local").join("state").join("rune-browser");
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
mod tests {
    use super::*;

    #[test]
    fn profile_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "rune-browser-profile-{}",
            now_ms()
        ));
        let profile = Profile {
            settings: StoredSettings {
                homepage: "https://example.com".into(),
                search_engine_url: crate::DEFAULT_SEARCH.into(),
                adblock_enabled: false,
                paused_hosts: vec!["news.example".into()],
                block_cosmetic: false,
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
        };
        save_profile(&dir, &profile).expect("save");
        let loaded = load_profile(&dir).expect("load");
        assert_eq!(loaded, profile);
        let _ = fs::remove_dir_all(&dir);
    }
}
