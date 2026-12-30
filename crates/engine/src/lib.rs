//! Browser engine abstraction for Rune Browser.
//!
//! UI code talks to [`BrowserEngine`]. Headless tests use [`MockEngine`].
//! Windows uses the WebView2 backend in [`webview2`].
//!
//! Page script uses [`EngineCommand::ExecuteScript`]. Pages talk back with
//! [`EngineEvent::WebMessage`]. Cosmetic filters still inject on document
//! creation in the WebView2 backend; `ExecuteScript` is a later evaluate.

mod mock;

#[cfg(target_os = "windows")]
pub mod webview2;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use adblock::AdBlocker;
use rune::{NativeView, Waker};

pub use mock::MockEngine;

/// Stable tab identifier shared with the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// Lifecycle of a download the engine is tracking for the shelf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DownloadStatus {
    InProgress,
    Paused,
    #[default]
    Completed,
    Interrupted,
}

/// WebView2 tracking-prevention level. Default Balanced matches the runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackingPreventionLevel {
    None,
    Basic,
    #[default]
    Balanced,
    Strict,
}

/// Resource kinds reported by the engine (mapped onto adblock-rust types).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Document,
    Subdocument,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Xhr,
    Fetch,
    Websocket,
    Other,
}

impl ResourceKind {
    pub fn as_adblock_type(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Subdocument => "subdocument",
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
            Self::Image => "image",
            Self::Font => "font",
            Self::Media => "media",
            Self::Xhr => "xhr",
            Self::Fetch => "fetch",
            Self::Websocket => "websocket",
            Self::Other => "other",
        }
    }
}

/// One custom entry for a tab's native right-click menu. `id` is opaque to the
/// engine; it comes back in [`EngineEvent::ContextMenuItemSelected`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextMenuEntry {
    pub id: String,
    pub label: String,
}

/// Commands the UI sends to a tab or the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineCommand {
    Navigate {
        tab: TabId,
        url: String,
    },
    Back {
        tab: TabId,
    },
    Forward {
        tab: TabId,
    },
    Reload {
        tab: TabId,
    },
    Stop {
        tab: TabId,
    },
    CloseTab {
        tab: TabId,
    },
    FocusTab {
        tab: TabId,
    },
    SetVisible {
        tab: TabId,
        visible: bool,
    },
    /// Run `script` in the tab's page context. Result callbacks are not surfaced in v1.
    ExecuteScript {
        tab: TabId,
        script: String,
    },
    /// Replace the custom right-click menu entries for `tab`.
    SetContextMenuItems {
        tab: TabId,
        items: Vec<ContextMenuEntry>,
    },
    /// Start or refresh a find-in-page session. An empty `query` stops find.
    FindStart {
        tab: TabId,
        query: String,
    },
    /// Move to the next find match. No-op when no session is active.
    FindNext {
        tab: TabId,
    },
    /// Move to the previous find match. No-op when no session is active.
    FindPrevious {
        tab: TabId,
    },
    /// Stop the find session and clear highlights.
    FindStop {
        tab: TabId,
    },
    /// Open the print dialog for `tab`. Older WebView2 runtimes skip print.
    Print {
        tab: TabId,
    },
    /// Pause an in-progress download. Unknown ids are ignored.
    PauseDownload {
        id: u64,
    },
    /// Resume a paused download. Unknown ids are ignored.
    ResumeDownload {
        id: u64,
    },
    /// Cancel an in-progress or paused download. Unknown ids are ignored.
    CancelDownload {
        id: u64,
    },
}

/// Events the engine delivers back to the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineEvent {
    UrlChanged {
        tab: TabId,
        url: String,
    },
    TitleChanged {
        tab: TabId,
        title: String,
    },
    LoadingChanged {
        tab: TabId,
        loading: bool,
    },
    ProgressChanged {
        tab: TabId,
        progress: f32,
    },
    HistoryChanged {
        tab: TabId,
        can_back: bool,
        can_forward: bool,
    },
    AdBlocked {
        tab: TabId,
        url: String,
        count: u32,
    },
    NewTabRequested {
        url: String,
    },
    FullscreenChanged {
        tab: TabId,
        active: bool,
    },
    Error {
        tab: Option<TabId>,
        message: String,
    },
    /// Page-to-host message. `json` is the WebView2 `WebMessageAsJson` payload
    /// (a JSON value). Android would map `postMessage` the same way.
    WebMessage {
        tab: TabId,
        json: String,
    },
    /// A custom native context-menu entry was selected. `id` matches the
    /// [`ContextMenuEntry`] the UI registered for this tab.
    ContextMenuItemSelected {
        tab: TabId,
        id: String,
    },
    /// Find-in-page match counts. `active_index` is 1-based, or `-1` when none.
    FindResult {
        tab: TabId,
        match_count: i32,
        active_index: i32,
    },
    /// A download started, progressed to a new path, or finished.
    /// `id` is unique for this engine process.
    DownloadUpdated {
        id: u64,
        tab: TabId,
        url: String,
        path: String,
        status: DownloadStatus,
    },
}

/// Platform-agnostic browser backend.
pub trait BrowserEngine {
    fn set_waker(&mut self, waker: Waker);
    fn set_adblocker(&mut self, adblocker: Arc<AdBlocker>);
    fn attach_tab(&mut self, tab: TabId, view: &NativeView);
    fn send(&mut self, cmd: EngineCommand);
    fn poll(&mut self);
    fn drain_events(&mut self) -> Vec<EngineEvent>;
    /// True while the backend still needs frames (for example waiting on a native view HWND).
    fn needs_frame(&self) -> bool {
        false
    }
    /// Scripts evaluated through [`EngineCommand::ExecuteScript`]. Empty when the backend does not record them.
    fn executed_scripts(&self) -> &[(TabId, String)] {
        &[]
    }
    /// Custom context-menu entries last set for `tab`. Empty when the backend does not record them.
    fn context_menu_items(&self, _tab: TabId) -> &[ContextMenuEntry] {
        &[]
    }
    fn set_zoom_factor(&mut self, _factor: f64) {}
    fn set_font_size_percent(&mut self, _percent: u16) {}
    fn set_https_only(&mut self, _enabled: bool) {}
    fn set_block_popups(&mut self, _enabled: bool) {}
    fn set_download_dir(&mut self, _dir: Option<PathBuf>) {}
    fn set_ask_download_save_as(&mut self, _enabled: bool) {}
    fn set_tracking_prevention_level(&mut self, _level: TrackingPreventionLevel) {}
    /// Delete every cookie on this profile, including first-party cookies.
    fn clear_cookies(&mut self) {}
    /// Clear cookies, cache, site storage, and related WebView2 browsing data.
    fn clear_browsing_data(&mut self) {}
    fn zoom_factor(&self) -> f64 {
        1.0
    }
    fn font_size_percent(&self) -> u16 {
        100
    }
    fn https_only(&self) -> bool {
        false
    }
    fn block_popups(&self) -> bool {
        false
    }
    fn download_dir(&self) -> Option<PathBuf> {
        None
    }
    fn ask_download_save_as(&self) -> bool {
        false
    }
    fn tracking_prevention_level(&self) -> TrackingPreventionLevel {
        TrackingPreventionLevel::Balanced
    }
    /// How many times [`Self::clear_cookies`] ran. Zero when the backend does not record it.
    fn cookies_cleared(&self) -> u32 {
        0
    }
    /// How many times [`Self::clear_browsing_data`] ran. Zero when the backend does not record it.
    fn browsing_data_cleared(&self) -> u32 {
        0
    }
    /// How many times [`EngineCommand::Print`] ran. Zero when the backend does not record it.
    fn prints_requested(&self) -> u32 {
        0
    }
    /// Push a fake download update. Returns `0` when the backend does not record it.
    fn inject_download(
        &mut self,
        _tab: TabId,
        _url: String,
        _path: String,
        _status: DownloadStatus,
    ) -> u64 {
        0
    }
    /// How many pause, resume, or cancel download commands ran.
    fn download_controls_requested(&self) -> u32 {
        0
    }
}

/// Map a WebView2 download state onto the shelf. A user pause reports
/// `INTERRUPTED` with reason `USER_PAUSED`; that stays [`DownloadStatus::Paused`].
pub fn map_webview_download_status(
    completed: bool,
    interrupted: bool,
    user_paused: bool,
    locally_paused: bool,
) -> DownloadStatus {
    if completed {
        DownloadStatus::Completed
    } else if interrupted && user_paused {
        DownloadStatus::Paused
    } else if interrupted {
        DownloadStatus::Interrupted
    } else if locally_paused {
        DownloadStatus::Paused
    } else {
        DownloadStatus::InProgress
    }
}

/// Suggested download file name from a WebView2 `ResultFilePath`.
pub fn download_file_name(suggested_path: &str) -> String {
    Path::new(suggested_path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("download")
        .to_string()
}

/// How the host should handle a download that is about to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadStartPlan {
    /// Leave the WebView2 default path and download UI.
    Default,
    /// Write to this path without prompting (already de-duplicated).
    AutoSave(PathBuf),
    /// Prompt with a Save dialog using this name and optional starting folder.
    Ask {
        file_name: String,
        initial_dir: Option<PathBuf>,
    },
}

/// Choose auto-save, save-as, or the engine default for a starting download.
pub fn plan_download_start(
    ask_save_as: bool,
    download_dir: Option<&Path>,
    suggested_path: &str,
) -> DownloadStartPlan {
    let file_name = download_file_name(suggested_path);
    if ask_save_as {
        return DownloadStartPlan::Ask {
            file_name,
            initial_dir: download_dir.map(Path::to_path_buf),
        };
    }
    match download_dir {
        Some(dir) => DownloadStartPlan::AutoSave(dedupe_download_path(dir, &file_name)),
        None => DownloadStartPlan::Default,
    }
}

/// True when `host` is loopback or a `.local` name and should stay on HTTP.
pub fn is_local_host(host: &str) -> bool {
    let host = host
        .trim()
        .trim_matches(|c| c == '[' || c == ']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
}

/// Host of an `http://` or `https://` URL, without port or userinfo.
pub fn url_host(url: &str) -> Option<String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        &url[url.len() - rest.len()..]
    } else {
        let rest = lower.strip_prefix("http://")?;
        &url[url.len() - rest.len()..]
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    if hostport.starts_with('[') {
        let end = hostport.find(']')?;
        return Some(hostport[1..end].to_string());
    }
    let host = hostport.split(':').next().unwrap_or(hostport);
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// HTTPS-only should cancel this navigation: `http://` to a non-local host.
pub fn should_block_http_navigation(https_only: bool, url: &str) -> bool {
    if !https_only {
        return false;
    }
    let lower = url.trim().to_ascii_lowercase();
    if !lower.starts_with("http://") {
        return false;
    }
    match url_host(url) {
        Some(host) => !is_local_host(&host),
        None => true,
    }
}

/// Open a new tab for a `window.open` / `target=_blank` request.
/// When pop-up blocking is on, only user-initiated requests open a tab.
pub fn should_open_new_tab(block_popups: bool, user_initiated: bool) -> bool {
    !block_popups || user_initiated
}

/// Pick `dir/file_name`, adding ` (1)`, ` (2)`, … when that path already exists.
pub fn dedupe_download_path(dir: &Path, file_name: &str) -> PathBuf {
    let file_name = Path::new(file_name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("download");
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 1..10_000 {
        let name = match ext {
            Some(ext) if !ext.is_empty() => format!("{stem} ({n}).{ext}"),
            _ => format!("{stem} ({n})"),
        };
        let next = dir.join(name);
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem} (dup)"))
}

/// Document-created script that sets the root font size. Empty at 100%.
pub fn font_size_script(percent: u16) -> String {
    if percent == 100 {
        String::new()
    } else {
        format!("document.documentElement.style.fontSize = '{percent}%';")
    }
}

/// Tell Windows that protocol and file associations changed.
///
/// No-op off Windows. Desktop default-browser registration calls this after
/// writing HKCU ProgId and capabilities keys.
pub fn notify_shell_assoc_changed() {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Shell::{
            SHCNE_ASSOCCHANGED, SHCNF_DWORD, SHCNF_FLUSH, SHChangeNotify,
        };
        // SAFETY: `SHCNE_ASSOCCHANGED` ignores the item pointers; both are `None`.
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_DWORD | SHCNF_FLUSH, None, None);
        }
    }
}

/// Construct the platform engine, falling back to [`MockEngine`] when WebView2 is unavailable.
pub fn platform_engine(adblocker: Arc<AdBlocker>) -> (Box<dyn BrowserEngine>, Option<String>) {
    #[cfg(target_os = "windows")]
    {
        match webview2::WebView2Engine::try_new(adblocker) {
            Ok(engine) => (Box::new(engine), None),
            Err(err) => (Box::new(MockEngine::new()), Some(err)),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = adblocker;
        (
            Box::new(MockEngine::new()),
            Some("This build uses the mock engine; native page rendering is Windows WebView2 for now.".into()),
        )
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
    fn should_open_new_tab_truth_table() {
        assert!(should_open_new_tab(false, false));
        assert!(should_open_new_tab(false, true));
        assert!(!should_open_new_tab(true, false));
        assert!(should_open_new_tab(true, true));
    }

    #[test]
    fn local_hosts_are_exempt_from_https_only() {
        assert!(is_local_host("localhost"));
        assert!(is_local_host("127.0.0.1"));
        assert!(is_local_host("::1"));
        assert!(is_local_host("printer.local"));
        assert!(!is_local_host("example.com"));
        assert!(!should_block_http_navigation(false, "http://example.com"));
        assert!(should_block_http_navigation(
            true,
            "http://example.com/path"
        ));
        assert!(!should_block_http_navigation(
            true,
            "http://localhost:3000/"
        ));
        assert!(!should_block_http_navigation(true, "https://example.com"));
        assert!(!should_block_http_navigation(true, "file:///tmp/page.html"));
    }

    #[test]
    fn dedupe_download_path_numbers_existing_files() {
        let dir = std::env::temp_dir().join(format!(
            "rune-engine-dedupe-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        let first = dedupe_download_path(&dir, "report.pdf");
        assert_eq!(first, dir.join("report.pdf"));
        fs::write(&first, b"one").expect("write first");
        let second = dedupe_download_path(&dir, "report.pdf");
        assert_eq!(second, dir.join("report (1).pdf"));
        fs::write(&second, b"two").expect("write second");
        let third = dedupe_download_path(&dir, "report.pdf");
        assert_eq!(third, dir.join("report (2).pdf"));
        let nested = dedupe_download_path(&dir, r"C:\tmp\notes.txt");
        assert_eq!(nested, dir.join("notes.txt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_download_start_asks_autosaves_or_defaults() {
        assert_eq!(
            download_file_name(r"C:\Users\me\Downloads\report.pdf"),
            "report.pdf"
        );
        assert_eq!(download_file_name(""), "download");
        assert_eq!(
            plan_download_start(false, None, r"C:\tmp\a.bin"),
            DownloadStartPlan::Default
        );
        assert_eq!(
            plan_download_start(true, None, r"C:\tmp\a.bin"),
            DownloadStartPlan::Ask {
                file_name: "a.bin".into(),
                initial_dir: None,
            }
        );
        assert_eq!(
            plan_download_start(true, Some(Path::new(r"C:\Downloads\Rune")), "photo.png"),
            DownloadStartPlan::Ask {
                file_name: "photo.png".into(),
                initial_dir: Some(PathBuf::from(r"C:\Downloads\Rune")),
            }
        );

        let dir = std::env::temp_dir().join(format!(
            "rune-engine-plan-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        fs::write(dir.join("report.pdf"), b"one").expect("seed");
        assert_eq!(
            plan_download_start(false, Some(&dir), "report.pdf"),
            DownloadStartPlan::AutoSave(dir.join("report (1).pdf"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_paused_interrupt_stays_paused() {
        assert_eq!(
            map_webview_download_status(false, true, true, false),
            DownloadStatus::Paused
        );
        assert_eq!(
            map_webview_download_status(false, true, false, false),
            DownloadStatus::Interrupted
        );
        assert_eq!(
            map_webview_download_status(true, false, false, true),
            DownloadStatus::Completed
        );
        assert_eq!(
            map_webview_download_status(false, false, false, true),
            DownloadStatus::Paused
        );
        assert_eq!(
            map_webview_download_status(false, false, false, false),
            DownloadStatus::InProgress
        );
    }
}
