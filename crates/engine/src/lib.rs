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

use std::sync::Arc;

use adblock::AdBlocker;
use rune::{NativeView, Waker};

pub use mock::MockEngine;

/// Stable tab identifier shared with the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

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
