//! `rune-extension.json` parsing and path checks.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// When a content script should run. E1 injects after navigation; this only orders scripts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunAt {
    DocumentStart,
    DocumentEnd,
    #[default]
    DocumentIdle,
}

/// Where a manifest came from. Runtime provenance only: never serialized
/// into `rune-extension.json`, so a first-party manifest stays byte-stable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ManifestOrigin {
    #[default]
    Rune,
    ChromeMv2,
    ChromeMv3,
}

impl ManifestOrigin {
    /// Manifest file name inside an install folder or package.
    pub fn manifest_file_name(&self) -> &'static str {
        match self {
            ManifestOrigin::Rune => "rune-extension.json",
            ManifestOrigin::ChromeMv2 | ManifestOrigin::ChromeMv3 => "manifest.json",
        }
    }

    /// Short label for Settings (`Rune`, `Chrome MV2`, `Chrome MV3`).
    pub fn label(&self) -> &'static str {
        match self {
            ManifestOrigin::Rune => "Rune",
            ManifestOrigin::ChromeMv2 => "Chrome MV2",
            ManifestOrigin::ChromeMv3 => "Chrome MV3",
        }
    }

    pub fn is_chrome(&self) -> bool {
        !matches!(self, ManifestOrigin::Rune)
    }
}

/// One content-script entry in the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentScript {
    #[serde(default)]
    pub matches: Vec<String>,
    #[serde(default)]
    pub exclude_matches: Vec<String>,
    #[serde(default)]
    pub js: Vec<String>,
    #[serde(default)]
    pub css: Vec<String>,
    #[serde(default)]
    pub run_at: RunAt,
}

/// Declarative block/allow host lists. Empty `matches` means all pages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestRule {
    #[serde(default)]
    pub matches: Vec<String>,
    #[serde(default)]
    pub block: Vec<String>,
    #[serde(default)]
    pub allow: Vec<String>,
}

/// Toolbar popup action. Runs `js` on matching tabs when the user presses it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextAction {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub matches: Vec<String>,
    #[serde(default)]
    pub js: Vec<String>,
}

/// Parsed `rune-extension.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub content_scripts: Vec<ContentScript>,
    #[serde(default)]
    pub request_rules: Vec<RequestRule>,
    #[serde(default)]
    pub actions: Vec<ContextAction>,
    /// Provenance of the source manifest. Skipped in serde so first-party
    /// manifests keep their existing shape; Chrome manifests set it when
    /// the best-effort subset loader converts them.
    #[serde(default, skip)]
    pub origin: ManifestOrigin,
}

/// Manifest loaded from an install folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtension {
    pub root: PathBuf,
    pub manifest: Manifest,
    /// Short notes about parts of a Chrome manifest that were not loaded
    /// (empty for first-party `rune-extension.json` installs).
    pub warnings: Vec<String>,
}

/// Permissions that stay off until the user enables the extension.
pub const SENSITIVE_PERMISSIONS: &[&str] = &["storage", "tabs"];

pub fn is_sensitive_permission(name: &str) -> bool {
    SENSITIVE_PERMISSIONS
        .iter()
        .any(|item| item.eq_ignore_ascii_case(name.trim()))
}

/// Reject remote URLs and empty install paths.
pub fn is_local_install_path(path: &str) -> bool {
    let path = path.trim();
    if path.is_empty() {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.contains("://"))
}

/// Relative asset path with no `..`, root, or prefix components.
pub fn is_safe_relative_path(rel: &str) -> bool {
    let rel = rel.trim();
    if rel.is_empty() {
        return false;
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    path.components().all(|part| match part {
        Component::Normal(name) => {
            let text = name.to_string_lossy();
            !text.is_empty() && text != ".." && !text.contains(':')
        }
        Component::CurDir => true,
        _ => false,
    })
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|err| format!("Invalid rune-extension.json: {err}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    if manifest.name.trim().is_empty() {
        return Err("Extension name is required.".into());
    }
    if manifest.version.trim().is_empty() {
        return Err("Extension version is required.".into());
    }
    if manifest.content_scripts.is_empty()
        && manifest.request_rules.is_empty()
        && manifest.actions.is_empty()
    {
        return Err("At least one content script, request rule, or action is required.".into());
    }
    crate::rules::validate_request_rules(&manifest.request_rules)?;
    for script in &manifest.content_scripts {
        if script.matches.is_empty() {
            return Err("Each content script needs at least one match pattern.".into());
        }
        if script
            .exclude_matches
            .iter()
            .any(|pattern| pattern.trim().is_empty())
        {
            return Err("Content-script exclude pattern is empty.".into());
        }
        if script.js.is_empty() && script.css.is_empty() {
            return Err("Each content script needs a js or css file.".into());
        }
        for rel in script.js.iter().chain(script.css.iter()) {
            if !is_safe_relative_path(rel) {
                return Err(format!("Unsafe script path: {rel}"));
            }
        }
    }
    for action in &manifest.actions {
        if action.title.trim().is_empty() {
            return Err("Each action needs a title.".into());
        }
        if action.matches.is_empty() {
            return Err("Each action needs at least one match pattern.".into());
        }
        if action.js.is_empty() {
            return Err("Each action needs a js file.".into());
        }
        for rel in &action.js {
            if !is_safe_relative_path(rel) {
                return Err(format!("Unsafe script path: {rel}"));
            }
        }
    }
    Ok(())
}

pub fn load_from_dir(dir: &Path) -> Result<LoadedExtension, String> {
    if !dir.is_dir() {
        return Err("Install path must be a local folder.".into());
    }
    // First-party manifest wins when both are present; a Chrome
    // `manifest.json` is loaded through the best-effort content-script
    // subset loader (see `crate::chrome`).
    let rune_path = dir.join("rune-extension.json");
    let chrome_path = dir.join(crate::chrome::CHROME_MANIFEST_NAME);
    let (manifest, warnings) = if rune_path.is_file() {
        let text = fs::read_to_string(&rune_path)
            .map_err(|_| "Folder is missing rune-extension.json.".to_string())?;
        (parse_manifest(&text)?, Vec::new())
    } else if chrome_path.is_file() {
        let text = fs::read_to_string(&chrome_path)
            .map_err(|_| "Folder is missing manifest.json.".to_string())?;
        crate::chrome::parse_chrome_manifest(&text, Some(dir))?
    } else {
        return Err(
            "Folder is missing rune-extension.json (or a Chrome manifest.json with content_scripts)."
                .into(),
        );
    };
    for script in &manifest.content_scripts {
        for rel in script.js.iter().chain(script.css.iter()) {
            require_asset(dir, rel)?;
        }
    }
    for action in &manifest.actions {
        for rel in &action.js {
            require_asset(dir, rel)?;
        }
    }
    Ok(LoadedExtension {
        root: dir.to_path_buf(),
        manifest,
        warnings,
    })
}

fn require_asset(dir: &Path, rel: &str) -> Result<(), String> {
    let path = dir.join(rel);
    if !path.is_file() {
        return Err(format!("Missing file: {rel}"));
    }
    if !is_within_dir(dir, &path) {
        return Err(format!("Unsafe script path: {rel}"));
    }
    Ok(())
}

fn is_within_dir(root: &Path, path: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    path.starts_with(root)
}

/// Stable id from name and install path.
pub fn extension_id(name: &str, install_path: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in name
        .trim()
        .as_bytes()
        .iter()
        .chain(install_path.trim().as_bytes())
    {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("ext-{hash:016x}")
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
    fn parse_errors_and_defaults() {
        assert!(parse_manifest("{}").is_err());
        assert!(parse_manifest(r#"{"name":"A","version":"1"}"#).is_err());
        let ok = parse_manifest(
            r#"{"name":"Hello","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["content.js"]}]}"#,
        )
        .expect("manifest");
        assert_eq!(ok.content_scripts[0].run_at, RunAt::DocumentIdle);
        assert!(ok.request_rules.is_empty());
        assert!(ok.actions.is_empty());
        let rules_only = parse_manifest(
            r#"{"name":"Rules","version":"1.0.0","request_rules":[{"block":["ads.example"]}]}"#,
        )
        .expect("rules-only manifest");
        assert!(rules_only.content_scripts.is_empty());
        assert_eq!(rules_only.request_rules[0].block, vec!["ads.example"]);
        let actions_only = parse_manifest(
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"Mark page","matches":["https://example.com/*"],"js":["action.js"]}]}"#,
        )
        .expect("actions-only manifest");
        assert!(actions_only.content_scripts.is_empty());
        assert_eq!(actions_only.actions[0].title, "Mark page");
        assert!(parse_manifest(
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"","matches":["https://example.com/*"],"js":["action.js"]}]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"Mark","matches":[],"js":["action.js"]}]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"Mark","matches":["https://example.com/*"],"js":[]}]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"Mark","matches":["https://example.com/*"],"js":["../escape.js"]}]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"name":"Rules","version":"1.0.0","request_rules":[{"block":["https://ads.example"]}]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"name":"Hello","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["../escape.js"]}]}"#
        )
        .is_err());
        assert!(!is_local_install_path("https://example.com/ext"));
        assert!(is_local_install_path(r"C:\ext\hello"));
        assert!(is_safe_relative_path("js/content.js"));
        assert!(!is_safe_relative_path("../secret.js"));
        assert!(is_sensitive_permission("storage"));
    }

    #[test]
    fn parse_exclude_matches_and_rejects_empty_pattern() {
        let ok = parse_manifest(
            r#"{"name":"Hello","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"exclude_matches":["https://example.com/admin*"],"js":["content.js"]}]}"#,
        )
        .expect("manifest");
        assert_eq!(
            ok.content_scripts[0].exclude_matches,
            vec!["https://example.com/admin*"]
        );
        assert_eq!(ok.origin, ManifestOrigin::Rune);
        assert!(parse_manifest(
            r#"{"name":"Hello","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"exclude_matches":[""],"js":["content.js"]}]}"#
        )
        .is_err());
    }

    #[test]
    fn load_from_dir_requires_action_js() {
        let dir = std::env::temp_dir().join(format!(
            "rune-ext-action-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("rune-extension.json"),
            r#"{"name":"Actions","version":"1.0.0","actions":[{"title":"Mark page","matches":["https://example.com/*"],"js":["action.js"]}]}"#,
        )
        .unwrap();
        assert!(load_from_dir(&dir).is_err());
        std::fs::write(dir.join("action.js"), "window.__runeAction=1;").unwrap();
        let loaded = load_from_dir(&dir).expect("action files present");
        assert_eq!(loaded.manifest.actions.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
