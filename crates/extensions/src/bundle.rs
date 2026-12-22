//! Build injectable scripts from enabled extensions.

use std::fs;
use std::path::Path;

use crate::manifest::{ContextAction, LoadedExtension, RunAt};
use crate::matches::url_matches_any;

/// One enabled extension ready for injection.
#[derive(Clone, Debug)]
pub struct InjectableExtension {
    pub id: String,
    pub root: std::path::PathBuf,
    pub manifest: crate::manifest::Manifest,
    pub storage_json: String,
    pub allow_storage: bool,
}

/// Scripts to evaluate for `url`, in injection order.
pub fn scripts_for_url(url: &str, extensions: &[InjectableExtension]) -> Vec<String> {
    let mut ordered: Vec<&InjectableExtension> = extensions.iter().collect();
    ordered.sort_by(|a, b| a.id.cmp(&b.id));

    let mut out = Vec::new();
    for run_at in [
        RunAt::DocumentStart,
        RunAt::DocumentEnd,
        RunAt::DocumentIdle,
    ] {
        for ext in &ordered {
            for script in &ext.manifest.content_scripts {
                if script.run_at != run_at
                    || !url_matches_any(url, &script.matches)
                    || url_matches_any(url, &script.exclude_matches)
                {
                    continue;
                }
                out.push(prelude(ext));
                for css in &script.css {
                    if let Ok(text) = read_asset(&ext.root, css) {
                        out.push(css_inject_script(&ext.id, css, &text));
                    }
                }
                for js in &script.js {
                    if let Ok(text) = read_asset(&ext.root, js) {
                        out.push(wrap_js(&ext.id, &text));
                    }
                }
            }
        }
    }
    out
}

/// Scripts for one toolbar action: storage prelude, then wrapped JS files.
pub fn action_scripts_for(ext: &InjectableExtension, action: &ContextAction) -> Vec<String> {
    let mut out = vec![prelude(ext)];
    for js in &action.js {
        if let Ok(text) = read_asset(&ext.root, js) {
            out.push(wrap_js(&ext.id, &text));
        }
    }
    out
}

fn prelude(ext: &InjectableExtension) -> String {
    let storage = if ext.allow_storage {
        ext.storage_json.as_str()
    } else {
        "{}"
    };
    format!(
        "(function(){{try{{window.__runeExt=window.__runeExt||{{}};var rec={{id:{id},storage:{storage}}};window.__runeExt[{id}]=rec;window.__runeCurrent=rec;}}catch(e){{}}}})();",
        id = json_string(&ext.id),
        storage = storage
    )
}

fn wrap_js(id: &str, source: &str) -> String {
    format!(
        "(function(){{try{{\n{source}\n}}catch(e){{}}}})();\n//# sourceURL=rune-ext-{id}.js",
        source = source,
        id = id
    )
}

fn css_inject_script(id: &str, file: &str, css: &str) -> String {
    let style_id = format!("rune-ext-{id}-{file}");
    format!(
        "(function(){{try{{var id={id};var s=document.getElementById(id);if(!s){{s=document.createElement('style');s.id=id;(document.documentElement||document.head).appendChild(s);}}s.textContent={css};}}catch(e){{}}}})();",
        id = json_string(&style_id),
        css = json_string(css)
    )
}

fn read_asset(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel)).map_err(|err| err.to_string())
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

/// Load a folder into an injectable record.
pub fn injectable_from_loaded(
    id: impl Into<String>,
    loaded: LoadedExtension,
    storage_json: String,
    allow_storage: bool,
) -> InjectableExtension {
    InjectableExtension {
        id: id.into(),
        root: loaded.root,
        manifest: loaded.manifest,
        storage_json,
        allow_storage,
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
    use crate::manifest::load_from_dir;
    use std::fs;

    fn write_ext(dir: &Path, id_js: &str, run_at: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("rune-extension.json"),
            format!(
                r#"{{"name":"{id_js}","version":"1.0.0","content_scripts":[{{"matches":["https://example.com/*"],"js":["content.js"],"css":["content.css"],"run_at":"{run_at}"}}]}}"#
            ),
        )
        .unwrap();
        fs::write(dir.join("content.js"), format!("window.{id_js}=1;")).unwrap();
        fs::write(dir.join("content.css"), "body{outline:1px solid red;}").unwrap();
    }

    #[test]
    fn orders_by_id_then_run_at_and_css_before_js() {
        let base = std::env::temp_dir().join(format!(
            "rune-ext-bundle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let late = base.join("late");
        let early = base.join("early");
        write_ext(&late, "late", "document_idle");
        write_ext(&early, "early", "document_start");
        let loaded_late = load_from_dir(&late).unwrap();
        let loaded_early = load_from_dir(&early).unwrap();
        let scripts = scripts_for_url(
            "https://example.com/page",
            &[
                injectable_from_loaded("ext-b", loaded_late, "{}".into(), false),
                injectable_from_loaded("ext-a", loaded_early, "{}".into(), false),
            ],
        );
        let joined = scripts.join("\n");
        let start = joined.find("window.early=1").expect("early");
        let idle = joined.find("window.late=1").expect("late");
        assert!(start < idle, "{joined}");
        let css = joined.find("outline:1px solid red").expect("css");
        let js = joined.find("window.early=1").unwrap();
        assert!(css < js, "{joined}");
        assert!(scripts_for_url("https://other.test/", &[]).is_empty());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn action_scripts_include_prelude_and_gated_storage() {
        let base = std::env::temp_dir().join(format!(
            "rune-ext-action-bundle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join("rune-extension.json"),
            r#"{"name":"Actions","version":"1.0.0","permissions":["storage"],"actions":[{"title":"Mark page","matches":["https://example.com/*"],"js":["action.js"]}]}"#,
        )
        .unwrap();
        fs::write(base.join("action.js"), "window.__runeAction=1;").unwrap();
        let loaded = load_from_dir(&base).unwrap();
        let action = loaded.manifest.actions[0].clone();
        let with_storage =
            injectable_from_loaded("ext-act", loaded.clone(), r#"{"seen":true}"#.into(), true);
        let scripts = action_scripts_for(&with_storage, &action);
        let joined = scripts.join("\n");
        assert!(joined.contains("window.__runeCurrent"), "{joined}");
        assert!(
            joined.contains("\"seen\":true") || joined.contains("seen"),
            "{joined}"
        );
        assert!(joined.contains("window.__runeAction=1"), "{joined}");

        let gated = injectable_from_loaded("ext-act", loaded, r#"{"seen":true}"#.into(), false);
        let gated_scripts = action_scripts_for(&gated, &action).join("\n");
        assert!(gated_scripts.contains("storage:{}"), "{gated_scripts}");
        assert!(!gated_scripts.contains("seen"), "{gated_scripts}");
        let _ = fs::remove_dir_all(&base);
    }
}
