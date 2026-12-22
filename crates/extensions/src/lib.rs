//! First-party Rune content-script extensions.
//!
//! Parses `rune-extension.json` (and, best-effort, Chrome `manifest.json`
//! content scripts), matches page URLs, and bundles CSS/JS for
//! `ExecuteScript` injection. Hosts own install, persistence, and the JS bridge.

#![forbid(unsafe_code)]

mod bundle;
mod chrome;
mod manifest;
mod matches;
mod package;
mod rules;

use std::fs;
use std::path::{Path, PathBuf};

pub use bundle::{
    InjectableExtension, action_scripts_for, injectable_from_loaded, scripts_for_url,
};
pub use chrome::{CHROME_MANIFEST_NAME, parse_chrome_manifest};
pub use manifest::{
    ContentScript, ContextAction, LoadedExtension, Manifest, ManifestOrigin, RequestRule, RunAt,
    SENSITIVE_PERMISSIONS, extension_id, is_local_install_path, is_safe_relative_path,
    is_sensitive_permission, load_from_dir, parse_manifest,
};
pub use matches::{url_matches, url_matches_any};
pub use package::{extension_content_hash, import_extension_zip, package_extension_dir};
pub use rules::{
    filter_source_for_manifest, filter_source_for_rules, normalize_rule_host,
    precise_request_rules, rule_count, rules_apply_to_url, rules_summary, scoped_checker,
    validate_request_rules,
};

/// Copy a validated extension folder into `dest`.
pub fn copy_extension_dir(src: &Path, dest: &Path) -> Result<LoadedExtension, String> {
    let loaded = load_from_dir(src)?;
    if dest.exists() {
        fs::remove_dir_all(dest).map_err(|err| err.to_string())?;
    }
    copy_dir(src, dest)?;
    load_from_dir(dest).map(|copied| LoadedExtension {
        root: copied.root,
        manifest: loaded.manifest,
        warnings: copied.warnings,
    })
}

fn copy_dir(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|err| err.to_string())?;
    for entry in fs::read_dir(src).map_err(|err| err.to_string())? {
        let entry = entry.map_err(|err| err.to_string())?;
        let from = entry.path();
        let name = entry.file_name();
        let to = dest.join(&name);
        let file_type = entry.file_type().map_err(|err| err.to_string())?;
        if file_type.is_dir() {
            copy_dir(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|err| err.to_string())?;
        }
    }
    Ok(())
}

/// Folder for one extension under the profile directory.
pub fn profile_extension_dir(profile_dir: &Path, id: &str) -> PathBuf {
    profile_dir.join("extensions").join(id)
}

pub fn storage_path(profile_dir: &Path, id: &str) -> PathBuf {
    profile_extension_dir(profile_dir, id).join("storage.json")
}

pub fn load_storage(profile_dir: &Path, id: &str) -> String {
    fs::read_to_string(storage_path(profile_dir, id)).unwrap_or_else(|_| "{}".into())
}

pub fn save_storage(profile_dir: &Path, id: &str, json: &str) -> Result<(), String> {
    let dir = profile_extension_dir(profile_dir, id);
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|err| format!("Storage must be JSON: {err}"))?;
    if !value.is_object() {
        return Err("Storage must be a JSON object.".into());
    }
    fs::write(
        storage_path(profile_dir, id),
        serde_json::to_string_pretty(&value).map_err(|err| err.to_string())?,
    )
    .map_err(|err| err.to_string())
}

pub fn reset_storage(profile_dir: &Path, id: &str) -> Result<(), String> {
    save_storage(profile_dir, id, "{}")
}

/// Allowlisted page-to-host bridge message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeCall {
    StorageSet { id: String, data: serde_json::Value },
}

/// Parse a WebView2 `WebMessageAsJson` payload. Unknown ops are ignored.
pub fn parse_bridge_message(json: &str) -> Option<BridgeCall> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let obj = if let Some(inner) = value.get("rune") {
        inner
    } else {
        &value
    };
    let op = obj.get("op")?.as_str()?;
    let id = obj.get("id")?.as_str()?.to_string();
    match op {
        "storage.set" => {
            let data = obj.get("data")?.clone();
            if !data.is_object() {
                return None;
            }
            Some(BridgeCall::StorageSet { id, data })
        }
        _ => None,
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(name)
    }

    #[test]
    fn fixtures_load_and_match() {
        for name in ["hello-world", "hide-element", "redirect-link"] {
            let loaded =
                load_from_dir(&fixture(name)).unwrap_or_else(|err| panic!("{name}: {err}"));
            assert!(!loaded.manifest.content_scripts.is_empty());
        }
        let rules = load_from_dir(&fixture("request-rules")).expect("request-rules");
        assert!(!rules.manifest.request_rules.is_empty());
        assert!(filter_source_for_manifest("rules", &rules.manifest).is_some());
        let actions = load_from_dir(&fixture("context-actions")).expect("context-actions");
        assert_eq!(actions.manifest.actions.len(), 1);
        let action = actions.manifest.actions[0].clone();
        let scripts = action_scripts_for(
            &injectable_from_loaded("actions", actions, r#"{"marked":1}"#.into(), true),
            &action,
        );
        assert!(scripts.iter().any(|s| s.contains("data-rune-action")));
        let hello = load_from_dir(&fixture("hello-world")).unwrap();
        let scripts = scripts_for_url(
            "https://example.com/",
            &[injectable_from_loaded(
                "hello",
                hello,
                r#"{"seen":true}"#.into(),
                true,
            )],
        );
        assert!(scripts.iter().any(|s| s.contains("data-rune-hello")));
        assert!(scripts.iter().any(|s| s.contains("seen")));
    }

    #[test]
    fn chrome_mv3_fixture_loads_injects_and_honors_excludes() {
        let loaded = load_from_dir(&fixture("chrome-mv3")).expect("chrome-mv3");
        assert_eq!(loaded.manifest.origin, ManifestOrigin::ChromeMv3);
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.manifest.permissions, vec!["storage"]);
        let ready = vec![injectable_from_loaded("chrome", loaded, "{}".into(), true)];
        let scripts = scripts_for_url("https://example.com/page", &ready);
        assert!(
            scripts.iter().any(|s| s.contains("data-rune-chrome-mv3")),
            "{scripts:?}"
        );
        // exclude_matches from the Chrome manifest suppresses injection.
        let excluded = scripts_for_url("https://example.com/admin/panel", &ready);
        assert!(excluded.is_empty(), "{excluded:?}");
        let unmatched = scripts_for_url("https://other.test/page", &ready);
        assert!(unmatched.is_empty(), "{unmatched:?}");
    }

    #[test]
    fn storage_roundtrip_and_bridge_allowlist() {
        let dir = std::env::temp_dir().join(format!(
            "rune-ext-storage-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        save_storage(&dir, "ext-1", r#"{"a":1}"#).unwrap();
        assert!(load_storage(&dir, "ext-1").contains("\"a\""));
        reset_storage(&dir, "ext-1").unwrap();
        assert_eq!(load_storage(&dir, "ext-1").trim(), "{}");
        assert!(
            parse_bridge_message(r#"{"op":"storage.set","id":"ext-1","data":{"n":2}}"#).is_some()
        );
        assert!(parse_bridge_message(r#"{"op":"fetch","id":"ext-1","url":"https://x"}"#).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
