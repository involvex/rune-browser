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

/// One content-script entry in the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentScript {
    #[serde(default)]
    pub matches: Vec<String>,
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
}

/// Manifest loaded from an install folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtension {
    pub root: PathBuf,
    pub manifest: Manifest,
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
    if manifest.content_scripts.is_empty() && manifest.request_rules.is_empty() {
        return Err("At least one content script or request rule is required.".into());
    }
    crate::rules::validate_request_rules(&manifest.request_rules)?;
    for script in &manifest.content_scripts {
        if script.matches.is_empty() {
            return Err("Each content script needs at least one match pattern.".into());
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
    Ok(())
}

pub fn load_from_dir(dir: &Path) -> Result<LoadedExtension, String> {
    if !dir.is_dir() {
        return Err("Install path must be a local folder.".into());
    }
    let manifest_path = dir.join("rune-extension.json");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|_| "Folder is missing rune-extension.json.".to_string())?;
    let manifest = parse_manifest(&text)?;
    for script in &manifest.content_scripts {
        for rel in script.js.iter().chain(script.css.iter()) {
            let path = dir.join(rel);
            if !path.is_file() {
                return Err(format!("Missing file: {rel}"));
            }
            if !is_within_dir(dir, &path) {
                return Err(format!("Unsafe script path: {rel}"));
            }
        }
    }
    Ok(LoadedExtension {
        root: dir.to_path_buf(),
        manifest,
    })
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
        let rules_only = parse_manifest(
            r#"{"name":"Rules","version":"1.0.0","request_rules":[{"block":["ads.example"]}]}"#,
        )
        .expect("rules-only manifest");
        assert!(rules_only.content_scripts.is_empty());
        assert_eq!(rules_only.request_rules[0].block, vec!["ads.example"]);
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
}
