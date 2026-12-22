//! Best-effort MV2 / MV3 subset loader: Chrome `manifest.json` -> Rune manifest.
//!
//! Only `content_scripts` are loaded, converted entry by entry into
//! first-party content scripts (`matches`, `exclude_matches`, `js`, `css`,
//! `run_at`). There is no Chrome extension host here: no `chrome.*` APIs, no
//! background page or service worker, no toolbar `action`, and no
//! `declarative_net_request`. Top-level features outside the subset are
//! reported as short warnings on the loaded extension instead of being
//! silently dropped, and documented in `crates/extensions/README.md`.
//!
//! This is a manifest translation, not a shim. Content scripts that call
//! `chrome.*` will fail in the page (the bundle wrapper catches the error),
//! exactly like any other page-context script.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::manifest::{ContentScript, Manifest, ManifestOrigin, RunAt, validate_manifest};

/// File name of a Chrome extension manifest inside an install folder.
pub const CHROME_MANIFEST_NAME: &str = "manifest.json";

/// Top-level Chrome keys whose features are not loaded by this subset.
/// Benign metadata (`icons`, `description`, `author`, ...) is not listed.
const UNSUPPORTED_TOP_LEVEL: &[&str] = &[
    "background",
    "action",
    "browser_action",
    "page_action",
    "side_panel",
    "sidebar_action",
    "declarative_net_request",
    "web_accessible_resources",
    "options_page",
    "options_ui",
    "sandbox",
    "chrome_url_overrides",
    "devtools_page",
    "commands",
    "content_security_policy",
    "native_messaging",
    "update_url",
];

/// Content-script entry keys this loader understands. Anything else on an
/// entry (`all_frames`, `match_about_blank`, `world`, `exclude_globs`, ...)
/// is ignored with a warning: scripts run in the top frame, in page context.
const SUPPORTED_ENTRY_KEYS: &[&str] = &["matches", "exclude_matches", "js", "css", "run_at"];

/// Parse a Chrome MV2/MV3 `manifest.json` into a first-party [`Manifest`].
///
/// `dir` is the install folder, used only to resolve a localized
/// `__MSG_name__` extension name from `_locales/<default_locale>/` when the
/// manifest declares `default_locale`. Pass `None` when no folder is
/// available; a localized name then fails to resolve.
///
/// Returns the converted manifest plus short warnings for unsupported parts.
pub fn parse_chrome_manifest(
    text: &str,
    dir: Option<&Path>,
) -> Result<(Manifest, Vec<String>), String> {
    let value: Value =
        serde_json::from_str(text).map_err(|err| format!("Invalid manifest.json: {err}"))?;
    let Some(obj) = value.as_object() else {
        return Err("Invalid manifest.json: expected a JSON object.".into());
    };

    let manifest_version = manifest_version(obj)?;
    let origin = match manifest_version {
        2 => ManifestOrigin::ChromeMv2,
        3 => ManifestOrigin::ChromeMv3,
        other => {
            return Err(format!(
                "Unsupported manifest_version {other} (expected 2 or 3)."
            ));
        }
    };

    let name = required_string(obj, "name")?;
    let name = resolve_localized_name(&name, obj, dir)?;
    let version = required_version(obj)?;
    let mut warnings = Vec::new();
    let permissions = collect_permissions(obj, &mut warnings)?;
    for key in UNSUPPORTED_TOP_LEVEL {
        if obj.contains_key(*key) {
            push_warning(&mut warnings, format!("\"{key}\" is not loaded"));
        }
    }
    let content_scripts = convert_content_scripts(obj, &mut warnings)?;
    if content_scripts.is_empty() {
        return Err(
            "Chrome manifest has no content_scripts to load. Only content scripts are supported."
                .into(),
        );
    }

    let manifest = Manifest {
        name,
        version,
        permissions,
        content_scripts,
        request_rules: Vec::new(),
        actions: Vec::new(),
        origin,
    };
    validate_manifest(&manifest)?;
    Ok((manifest, warnings))
}

fn manifest_version(obj: &serde_json::Map<String, Value>) -> Result<u64, String> {
    match obj.get("manifest_version") {
        Some(Value::Number(number)) => number
            .as_u64()
            .ok_or_else(|| "Chrome manifest needs manifest_version 2 or 3.".to_string()),
        Some(Value::String(text)) => text
            .trim()
            .parse::<u64>()
            .map_err(|_| "Chrome manifest needs manifest_version 2 or 3.".to_string()),
        _ => Err("Chrome manifest needs manifest_version 2 or 3.".into()),
    }
}

fn required_string(obj: &serde_json::Map<String, Value>, field: &str) -> Result<String, String> {
    let text = obj
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if text.is_empty() {
        return Err(format!("Chrome manifest needs a \"{field}\"."));
    }
    Ok(text.to_string())
}

fn required_version(obj: &serde_json::Map<String, Value>) -> Result<String, String> {
    match obj.get("version") {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.trim().to_string()),
        Some(Value::Number(number)) => Ok(number.to_string()),
        _ => Err("Chrome manifest needs a \"version\".".into()),
    }
}

/// Resolve `__MSG_key__` through `_locales/<default_locale>/messages.json`.
/// Any other name is used as written.
fn resolve_localized_name(
    name: &str,
    obj: &serde_json::Map<String, Value>,
    dir: Option<&Path>,
) -> Result<String, String> {
    let Some(key) = name
        .strip_prefix("__MSG_")
        .and_then(|rest| rest.strip_suffix("__"))
    else {
        return Ok(name.to_string());
    };
    let key = key.trim();
    if key.is_empty() {
        return Ok(name.to_string());
    }
    let Some(dir) = dir else {
        return Err(format!(
            "Cannot resolve localized extension name \"{name}\" without an install folder."
        ));
    };
    let locale = obj
        .get("default_locale")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if locale.is_empty() {
        return Err(format!(
            "Localized extension name \"{name}\" needs a default_locale."
        ));
    }
    let messages_path = dir.join("_locales").join(locale).join("messages.json");
    let text = fs::read_to_string(&messages_path).map_err(|_| {
        format!(
            "Localized extension name \"{name}\" needs {} (missing).",
            messages_path.display()
        )
    })?;
    let messages: Value = serde_json::from_str(&text)
        .map_err(|err| format!("Invalid {}: {err}", messages_path.display()))?;
    let Some(entries) = messages.as_object() else {
        return Err(format!(
            "Invalid {}: expected a JSON object.",
            messages_path.display()
        ));
    };
    let found = entries
        .iter()
        .find(|(entry_key, _)| entry_key.eq_ignore_ascii_case(key))
        .and_then(|(_, entry)| entry.get("message"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|message| !message.is_empty());
    found
        .map(str::to_string)
        .ok_or_else(|| format!("Localized extension name \"{name}\" was not found in {locale}."))
}

fn collect_permissions(
    obj: &serde_json::Map<String, Value>,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let mut permissions: Vec<String> = Vec::new();
    for field in ["permissions", "host_permissions"] {
        for perm in string_array(obj, field)? {
            let perm = perm.trim();
            if perm.is_empty() {
                return Err(format!("Chrome manifest \"{field}\" has an empty entry."));
            }
            if is_host_permission(perm) {
                // Host grants travel with the match patterns in Rune
                // manifests; they are not API permissions.
                continue;
            }
            if perm.eq_ignore_ascii_case("activeTab") {
                push_warning(warnings, "\"activeTab\" permission is not loaded".into());
                continue;
            }
            if !permissions
                .iter()
                .any(|item| item.eq_ignore_ascii_case(perm))
            {
                permissions.push(perm.to_string());
            }
        }
    }
    Ok(permissions)
}

fn is_host_permission(perm: &str) -> bool {
    perm.contains("://")
        || perm == "<all_urls>"
        || perm == "*"
        || perm.starts_with("*.")
        || perm.starts_with("https://")
        || perm.starts_with("http://")
        || perm.starts_with("file://")
}

fn convert_content_scripts(
    obj: &serde_json::Map<String, Value>,
    warnings: &mut Vec<String>,
) -> Result<Vec<ContentScript>, String> {
    let raw = string_array_entries(obj, "content_scripts")?;
    let mut out = Vec::new();
    for (index, entry) in raw.iter().enumerate() {
        let Some(entry_obj) = entry.as_object() else {
            return Err(format!("content_scripts[{index}] must be an object."));
        };
        for key in entry_obj.keys() {
            if !SUPPORTED_ENTRY_KEYS.contains(&key.as_str()) {
                push_warning(
                    warnings,
                    format!("\"{key}\" in content_scripts[{index}] is ignored"),
                );
            }
        }
        let matches = entry_string_array(entry_obj, "matches", index)?;
        if matches.is_empty() {
            return Err(format!(
                "content_scripts[{index}] needs at least one match pattern."
            ));
        }
        if matches.iter().any(|pattern| pattern.trim().is_empty()) {
            return Err(format!(
                "content_scripts[{index}] has an empty match pattern."
            ));
        }
        let exclude_matches = entry_string_array(entry_obj, "exclude_matches", index)?;
        let js = entry_string_array(entry_obj, "js", index)?;
        let css = entry_string_array(entry_obj, "css", index)?;
        let run_at = match entry_obj.get("run_at") {
            None => RunAt::DocumentIdle,
            Some(Value::String(text)) => match text.trim() {
                "document_start" => RunAt::DocumentStart,
                "document_end" => RunAt::DocumentEnd,
                "document_idle" => RunAt::DocumentIdle,
                other => {
                    return Err(format!(
                        "content_scripts[{index}] has unsupported run_at \"{other}\"."
                    ));
                }
            },
            Some(_) => {
                return Err(format!("content_scripts[{index}].run_at must be a string."));
            }
        };
        out.push(ContentScript {
            matches,
            exclude_matches,
            js,
            css,
            run_at,
        });
    }
    Ok(out)
}

fn string_array(obj: &serde_json::Map<String, Value>, field: &str) -> Result<Vec<String>, String> {
    match obj.get(field) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("Chrome manifest \"{field}\" must be strings."))
            })
            .collect(),
        Some(_) => Err(format!(
            "Chrome manifest \"{field}\" must be an array of strings."
        )),
    }
}

fn string_array_entries(
    obj: &serde_json::Map<String, Value>,
    field: &str,
) -> Result<Vec<Value>, String> {
    match obj.get(field) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(_) => Err(format!("Chrome manifest \"{field}\" must be an array.")),
    }
}

fn entry_string_array(
    entry: &serde_json::Map<String, Value>,
    field: &str,
    index: usize,
) -> Result<Vec<String>, String> {
    match entry.get(field) {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("content_scripts[{index}].{field} must be strings."))
            })
            .collect(),
        Some(_) => Err(format!(
            "content_scripts[{index}].{field} must be an array of strings."
        )),
    }
}

fn push_warning(warnings: &mut Vec<String>, warning: String) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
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
    use std::path::PathBuf;

    fn parse(text: &str) -> (Manifest, Vec<String>) {
        parse_chrome_manifest(text, None).expect("chrome manifest")
    }

    #[test]
    fn mv3_content_scripts_convert_and_permissions_filter() {
        let (manifest, warnings) = parse(
            r#"{
              "manifest_version": 3,
              "name": "MV3 Example",
              "version": "1.2.3",
              "permissions": ["storage", "tabs"],
              "host_permissions": ["https://example.com/*"],
              "content_scripts": [{
                "matches": ["https://example.com/*"],
                "exclude_matches": ["https://example.com/admin*"],
                "js": ["content.js"],
                "css": ["content.css"],
                "run_at": "document_start"
              }]
            }"#,
        );
        assert_eq!(manifest.origin, ManifestOrigin::ChromeMv3);
        assert_eq!(manifest.origin.label(), "Chrome MV3");
        assert_eq!(manifest.name, "MV3 Example");
        assert_eq!(manifest.version, "1.2.3");
        // Host permissions are not API permissions.
        assert_eq!(manifest.permissions, vec!["storage", "tabs"]);
        assert_eq!(manifest.content_scripts.len(), 1);
        let script = &manifest.content_scripts[0];
        assert_eq!(script.matches, vec!["https://example.com/*"]);
        assert_eq!(script.exclude_matches, vec!["https://example.com/admin*"]);
        assert_eq!(script.js, vec!["content.js"]);
        assert_eq!(script.css, vec!["content.css"]);
        assert_eq!(script.run_at, RunAt::DocumentStart);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn mv2_host_patterns_in_permissions_and_default_run_at() {
        let (manifest, _) = parse(
            r#"{
              "manifest_version": 2,
              "name": "MV2 Example",
              "version": "0.9",
              "permissions": ["https://*.example.com/*", "storage"],
              "content_scripts": [{"matches": ["<all_urls>"], "js": ["a.js"]}]
            }"#,
        );
        assert_eq!(manifest.origin, ManifestOrigin::ChromeMv2);
        assert_eq!(manifest.permissions, vec!["storage"]);
        assert_eq!(manifest.content_scripts[0].run_at, RunAt::DocumentIdle);
        assert!(manifest.content_scripts[0].exclude_matches.is_empty());
    }

    #[test]
    fn unsupported_top_level_keys_become_warnings_not_errors() {
        let (manifest, warnings) = parse(
            r#"{
              "manifest_version": 3,
              "name": "Background Example",
              "version": "1.0.0",
              "background": {"service_worker": "sw.js"},
              "action": {"default_popup": "popup.html"},
              "declarative_net_request": {"rule_resources": []},
              "content_scripts": [{"matches": ["https://example.com/*"], "js": ["content.js"]}]
            }"#,
        );
        assert_eq!(manifest.content_scripts.len(), 1);
        assert!(
            warnings.iter().any(|w| w.contains("\"background\"")),
            "{warnings:?}"
        );
        assert!(
            warnings.iter().any(|w| w.contains("\"action\"")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("\"declarative_net_request\"")),
            "{warnings:?}"
        );
    }

    #[test]
    fn unsupported_entry_keys_warn_and_run_at_is_checked() {
        let (_, warnings) = parse(
            r#"{
              "manifest_version": 3,
              "name": "Frames",
              "version": "1.0.0",
              "content_scripts": [{
                "matches": ["https://example.com/*"],
                "js": ["content.js"],
                "all_frames": true,
                "exclude_globs": ["*/admin*"]
              }]
            }"#,
        );
        assert!(
            warnings.iter().any(|w| w.contains("\"all_frames\"")),
            "{warnings:?}"
        );
        assert!(
            warnings.iter().any(|w| w.contains("\"exclude_globs\"")),
            "{warnings:?}"
        );

        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"Bad","version":"1","content_scripts":[{"matches":["https://example.com/*"],"js":["a.js"],"run_at":"document_middle"}]}"#,
            None
        )
        .is_err());
    }

    #[test]
    fn rejects_missing_or_unsupported_manifest_shapes() {
        // No content_scripts: nothing this loader can honestly run.
        assert!(
            parse_chrome_manifest(
                r#"{"manifest_version":3,"name":"NoScripts","version":"1"}"#,
                None
            )
            .is_err()
        );
        // Unsupported manifest version.
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":4,"name":"Future","version":"1","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        // Missing name / version / manifest_version.
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"version":"1","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"NoVersion","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        assert!(parse_chrome_manifest(
            r#"{"name":"NoVersionKey","version":"1","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        // Entry without matches or without any asset.
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"NoMatch","version":"1","content_scripts":[{"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"NoAsset","version":"1","content_scripts":[{"matches":["<all_urls>"]}]}"#,
            None
        )
        .is_err());
        // Unsafe asset path still rejected through manifest validation.
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":2,"name":"Escape","version":"1","content_scripts":[{"matches":["<all_urls>"],"js":["../evil.js"]}]}"#,
            None
        )
        .is_err());
    }

    #[test]
    fn localized_name_resolves_from_default_locale() {
        let dir = std::env::temp_dir().join(format!(
            "rune-ext-locales-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let locale_dir = dir.join("_locales").join("en");
        fs::create_dir_all(&locale_dir).unwrap();
        fs::write(
            locale_dir.join("messages.json"),
            r#"{"appName":{"message":"Localized Example","description":"x"}}"#,
        )
        .unwrap();
        let (manifest, _) = parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"__MSG_appName__","default_locale":"en","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            Some(&dir),
        )
        .expect("localized");
        assert_eq!(manifest.name, "Localized Example");
        // Without a folder the placeholder cannot resolve.
        assert!(parse_chrome_manifest(
            r#"{"manifest_version":3,"name":"__MSG_appName__","default_locale":"en","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["a.js"]}]}"#,
            None
        )
        .is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_from_dir_prefers_rune_manifest_and_loads_chrome_folder() {
        let base = std::env::temp_dir().join(format!(
            "rune-ext-chrome-load-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let chrome_dir = base.join("chrome");
        fs::create_dir_all(&chrome_dir).unwrap();
        fs::write(
            chrome_dir.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Folder MV3","version":"1.0.0","content_scripts":[{"matches":["https://example.com/*"],"js":["content.js"]}]}"#,
        )
        .unwrap();
        fs::write(chrome_dir.join("content.js"), "window.__mv3=1;").unwrap();
        let loaded = crate::manifest::load_from_dir(&chrome_dir).expect("chrome folder");
        assert_eq!(loaded.manifest.origin, ManifestOrigin::ChromeMv3);
        assert_eq!(loaded.manifest.name, "Folder MV3");
        assert!(loaded.warnings.is_empty());

        // Missing asset is still an error for Chrome folders.
        fs::remove_file(chrome_dir.join("content.js")).unwrap();
        assert!(crate::manifest::load_from_dir(&chrome_dir).is_err());

        // Both manifests present: the first-party one wins.
        let both_dir = base.join("both");
        fs::create_dir_all(&both_dir).unwrap();
        fs::write(
            both_dir.join("rune-extension.json"),
            r#"{"name":"Rune Wins","version":"2.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["content.js"]}]}"#,
        )
        .unwrap();
        fs::write(
            both_dir.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Chrome Loses","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["content.js"]}]}"#,
        )
        .unwrap();
        fs::write(both_dir.join("content.js"), "window.__both=1;").unwrap();
        let loaded = crate::manifest::load_from_dir(&both_dir).expect("both");
        assert_eq!(loaded.manifest.name, "Rune Wins");
        assert_eq!(loaded.manifest.origin, ManifestOrigin::Rune);

        // Neither manifest: clear error naming both options.
        let empty_dir = base.join("empty");
        fs::create_dir_all(&empty_dir).unwrap();
        let err = crate::manifest::load_from_dir(&empty_dir).expect_err("empty");
        assert!(err.contains("rune-extension.json"), "{err}");
        assert!(err.contains("manifest.json"), "{err}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn example_fixture_loads_as_mv3() {
        let dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join("chrome-mv3");
        let loaded = crate::manifest::load_from_dir(&dir).expect("chrome-mv3 example");
        assert_eq!(loaded.manifest.origin, ManifestOrigin::ChromeMv3);
        assert_eq!(loaded.manifest.content_scripts[0].js, vec!["content.js"]);
        assert!(
            !loaded.manifest.content_scripts[0]
                .exclude_matches
                .is_empty()
        );
    }
}
