//! Open a downloaded file or reveal it in the system file manager.

use std::path::Path;
use std::process::Command;

use rune_browser::DownloadOpen;

/// Open `path` with the default app, or show it in its folder.
pub fn open_download(path: &Path, kind: DownloadOpen) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("That download has no file path yet.".into());
    }
    match kind {
        DownloadOpen::File => open_file(path),
        DownloadOpen::Folder => open_folder(path),
    }
}

fn open_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("That download is no longer on disk.".into());
    }
    spawn_open(path)
}

fn open_folder(path: &Path) -> Result<(), String> {
    if path.is_file() {
        return spawn_reveal(path);
    }
    let folder = if path.is_dir() {
        path
    } else {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| "That download folder is missing.".to_string())?
    };
    if !folder.is_dir() {
        return Err("That download folder is missing.".into());
    }
    spawn_open(folder)
}

fn spawn_open(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open {}: {err}", path.display()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("Opening downloads is available in the Windows desktop app.".into())
    }
}

fn spawn_reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open the folder for {}: {err}", path.display()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("Opening downloads is available in the Windows desktop app.".into())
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
    use std::fs;

    #[test]
    fn missing_download_file_is_an_error() {
        let err = open_download(
            Path::new(r"C:\definitely-missing-rune-download.bin"),
            DownloadOpen::File,
        )
        .expect_err("missing file");
        assert!(err.contains("no longer on disk"));
    }

    #[test]
    fn missing_download_folder_is_an_error() {
        let dir = std::env::temp_dir().join(format!(
            "rune-download-open-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let missing = dir.join("gone.bin");
        let err = open_download(&missing, DownloadOpen::Folder).expect_err("missing folder");
        assert!(err.contains("folder is missing"));
        let _ = fs::remove_dir_all(&dir);
    }
}
