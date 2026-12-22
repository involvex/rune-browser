//! `.rune-ext.zip` packaging, import, and content hashing.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::chrome::CHROME_MANIFEST_NAME;
use crate::manifest::{LoadedExtension, Manifest, is_safe_relative_path, load_from_dir};

const MANIFEST_NAME: &str = "rune-extension.json";

/// SHA-256 of the manifest plus every referenced content-script and action asset.
///
/// Paths are hashed in sorted `/`-normalized order so a folder install and a
/// `.rune-ext.zip` import of the same files produce the same `sha256:<hex>`.
/// The manifest path follows the install origin (`rune-extension.json`, or
/// `manifest.json` for a Chrome subset install).
pub fn extension_content_hash(dir: &Path, manifest: &Manifest) -> Result<String, String> {
    let mut hasher = Sha256::new();
    for rel in hashed_paths(dir, manifest)? {
        hasher.update(rel.as_bytes());
        hasher.update([0]);
        let bytes = fs::read(dir.join(&rel)).map_err(|err| err.to_string())?;
        hasher.update(&bytes);
        hasher.update([0]);
    }
    Ok(format_sha256(hasher.finalize().as_slice()))
}

/// Write `src` to `dest_zip` as a `.rune-ext.zip` and return the content hash.
pub fn package_extension_dir(src: &Path, dest_zip: &Path) -> Result<String, String> {
    let loaded = load_from_dir(src)?;
    if let Some(parent) = dest_zip.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let file = File::create(dest_zip).map_err(|err| err.to_string())?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for rel in hashed_paths(src, &loaded.manifest)? {
        let bytes = fs::read(src.join(&rel)).map_err(|err| err.to_string())?;
        zip.start_file(&rel, options)
            .map_err(|err| err.to_string())?;
        zip.write_all(&bytes).map_err(|err| err.to_string())?;
    }
    zip.finish().map_err(|err| err.to_string())?;
    extension_content_hash(src, &loaded.manifest)
}

/// Extract a `.rune-ext.zip` into `dest_dir`, then load and hash the result.
pub fn import_extension_zip(
    zip_path: &Path,
    dest_dir: &Path,
) -> Result<(LoadedExtension, String), String> {
    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|err| err.to_string())?;
    }
    fs::create_dir_all(dest_dir).map_err(|err| err.to_string())?;
    let file = File::open(zip_path).map_err(|err| err.to_string())?;
    let mut archive =
        ZipArchive::new(file).map_err(|err| format!("Invalid extension zip: {err}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|err| format!("Invalid extension zip: {err}"))?;
        let raw_name = entry
            .name()
            .map_err(|err| format!("Invalid extension zip: {err}"))?
            .replace('\\', "/");
        let name = raw_name.trim_end_matches('/').trim();
        if name.is_empty() {
            continue;
        }
        if !is_safe_relative_path(name) {
            if let Err(_err) = fs::remove_dir_all(dest_dir) {
                // The unsafe path is still rejected even if cleanup fails.
            }
            return Err(format!("Unsafe zip path: {raw_name}"));
        }
        let out = dest_dir.join(name);
        if entry.is_dir() || raw_name.ends_with('/') {
            fs::create_dir_all(&out).map_err(|err| err.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let mut dest = File::create(&out).map_err(|err| err.to_string())?;
        io::copy(&mut entry, &mut dest).map_err(|err| err.to_string())?;
        dest.flush().map_err(|err| err.to_string())?;
        if !is_within_dir(dest_dir, &out) {
            if let Err(_err) = fs::remove_dir_all(dest_dir) {
                // The unsafe path is still rejected even if cleanup fails.
            }
            return Err(format!("Unsafe zip path: {raw_name}"));
        }
    }
    let loaded = load_from_dir(dest_dir)?;
    let hash = extension_content_hash(dest_dir, &loaded.manifest)?;
    Ok((loaded, hash))
}

/// Manifest file present in `dir`, falling back to the manifest's origin
/// when neither file exists (the read then reports the missing file).
fn manifest_file_name_for(dir: &Path, manifest: &Manifest) -> String {
    if dir.join(MANIFEST_NAME).is_file() {
        MANIFEST_NAME.to_string()
    } else if dir.join(CHROME_MANIFEST_NAME).is_file() {
        CHROME_MANIFEST_NAME.to_string()
    } else {
        manifest.origin.manifest_file_name().to_string()
    }
}

fn hashed_paths(dir: &Path, manifest: &Manifest) -> Result<BTreeSet<String>, String> {
    let mut paths = BTreeSet::new();
    paths.insert(manifest_file_name_for(dir, manifest));
    for script in &manifest.content_scripts {
        for rel in script.js.iter().chain(script.css.iter()) {
            paths.insert(normalize_asset(rel)?);
        }
    }
    for action in &manifest.actions {
        for rel in &action.js {
            paths.insert(normalize_asset(rel)?);
        }
    }
    Ok(paths)
}

fn normalize_asset(rel: &str) -> Result<String, String> {
    if !is_safe_relative_path(rel) {
        return Err(format!("Unsafe script path: {rel}"));
    }
    Ok(rel.trim().replace('\\', "/"))
}

fn format_sha256(bytes: &[u8]) -> String {
    let mut hex = String::from("sha256:");
    for byte in bytes {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use zip::write::SimpleFileOptions;

    fn temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rune-ext-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ))
    }

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(name)
    }

    #[test]
    fn package_import_roundtrip_matches_hash() {
        let src = fixture("hello-world");
        let zip_path = temp_dir("roundtrip").with_extension("rune-ext.zip");
        let dest = temp_dir("roundtrip-dest");
        let packed = package_extension_dir(&src, &zip_path).expect("package");
        let (loaded, imported) = import_extension_zip(&zip_path, &dest).expect("import");
        let original = load_from_dir(&src).expect("source");
        assert_eq!(loaded.manifest, original.manifest);
        assert_eq!(packed, imported);
        assert_eq!(
            packed,
            extension_content_hash(&src, &original.manifest).expect("hash")
        );
        assert!(packed.starts_with("sha256:"));
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn chrome_package_import_roundtrip_matches_hash() {
        let src = fixture("chrome-mv3");
        let zip_path = temp_dir("chrome-roundtrip").with_extension("rune-ext.zip");
        let dest = temp_dir("chrome-roundtrip-dest");
        let packed = package_extension_dir(&src, &zip_path).expect("package chrome");
        let (loaded, imported) = import_extension_zip(&zip_path, &dest).expect("import chrome");
        let original = load_from_dir(&src).expect("source chrome");
        assert_eq!(
            loaded.manifest.origin,
            crate::manifest::ManifestOrigin::ChromeMv3
        );
        assert_eq!(loaded.manifest, original.manifest);
        assert_eq!(packed, imported);
        assert!(dest.join("manifest.json").is_file());
        assert!(!dest.join("rune-extension.json").exists());
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn import_rejects_zip_slip() {
        let zip_path = temp_dir("slip").with_extension("zip");
        let dest = temp_dir("slip-dest");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let options = SimpleFileOptions::default();
            zip.start_file("../evil.js", options).unwrap();
            zip.write_all(b"window.__evil=1;").unwrap();
            zip.finish().unwrap();
        }
        let err = import_extension_zip(&zip_path, &dest).expect_err("zip-slip");
        assert!(err.contains("Unsafe zip path"), "{err}");
        assert!(!dest.join("..").join("evil.js").exists());
        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&dest);
    }

    #[test]
    fn content_hash_is_stable_and_sensitive() {
        let dir = temp_dir("hash");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("rune-extension.json"),
            r#"{"name":"Hash","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["content.js"],"css":["hide.css"]}]}"#,
        )
        .unwrap();
        fs::write(dir.join("content.js"), "window.__a=1;").unwrap();
        fs::write(dir.join("hide.css"), "body{}").unwrap();
        let loaded = load_from_dir(&dir).unwrap();
        let first = extension_content_hash(&dir, &loaded.manifest).unwrap();
        let second = extension_content_hash(&dir, &loaded.manifest).unwrap();
        assert_eq!(first, second);
        fs::write(dir.join("content.js"), "window.__a=2;").unwrap();
        let changed = extension_content_hash(&dir, &loaded.manifest).unwrap();
        assert_ne!(first, changed);
        let _ = fs::remove_dir_all(&dir);
    }
}
