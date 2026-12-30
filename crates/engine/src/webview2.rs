//! Windows WebView2 backend. COM stays on the UI thread.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;

use adblock::AdBlocker;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{NativeView, Waker};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
    COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
    COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
    COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_SERVICE_WORKERS, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
    COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
    COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST, CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2, ICoreWebView2_2, ICoreWebView2_4, ICoreWebView2_11, ICoreWebView2_13,
    ICoreWebView2_16, ICoreWebView2_28, ICoreWebView2Controller, ICoreWebView2CookieManager,
    ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs,
    ICoreWebView2Environment, ICoreWebView2Environment9, ICoreWebView2Environment15,
    ICoreWebView2Find, ICoreWebView2Profile2, ICoreWebView2Profile3,
};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, ClearBrowsingDataCompletedHandler,
    CoTaskMemPWSTR, ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CustomItemSelectedEventHandler, DocumentTitleChangedEventHandler, DownloadStartingEventHandler,
    ExecuteScriptCompletedHandler, FindActiveMatchIndexChangedEventHandler,
    FindMatchCountChangedEventHandler, FindStartCompletedHandler, HistoryChangedEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, SourceChangedEventHandler, StateChangedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, RECT, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IStream,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FileSaveDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT,
    SHCreateItemFromParsingName, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{BOOL, HRESULT, HSTRING, Interface, PCWSTR, PWSTR};

use crate::{
    BrowserEngine, ContextMenuEntry, DownloadStartPlan, DownloadStatus, EngineCommand, EngineEvent,
    TabId, TrackingPreventionLevel, font_size_script, map_webview_download_status,
    plan_download_start, should_block_http_navigation, should_open_new_tab,
};

struct Shared {
    events: RefCell<Vec<EngineEvent>>,
    waker: RefCell<Option<Waker>>,
    adblocker: RefCell<Arc<AdBlocker>>,
    blocked: RefCell<HashMap<u64, u32>>,
    page_url: RefCell<HashMap<u64, String>>,
    cosmetic_ids: RefCell<HashMap<u64, String>>,
    font_ids: RefCell<HashMap<u64, String>>,
    context_menus: RefCell<HashMap<u64, Vec<ContextMenuEntry>>>,
    zoom_factor: RefCell<f64>,
    font_size_percent: RefCell<u16>,
    https_only: RefCell<bool>,
    block_popups: RefCell<bool>,
    download_dir: RefCell<Option<PathBuf>>,
    ask_download_save_as: RefCell<bool>,
    tracking_prevention_level: RefCell<TrackingPreventionLevel>,
    pending_clear_cookies: RefCell<bool>,
    pending_clear_browsing_data: RefCell<bool>,
    cookies_cleared: RefCell<u32>,
    browsing_data_cleared: RefCell<u32>,
    prints_requested: RefCell<u32>,
    next_download_id: RefCell<u64>,
    download_ops: RefCell<HashMap<u64, (TabId, ICoreWebView2DownloadOperation)>>,
    paused_downloads: RefCell<HashSet<u64>>,
}

impl Shared {
    fn push(&self, event: EngineEvent) {
        self.events.borrow_mut().push(event);
        self.wake();
    }

    fn wake(&self) {
        if let Some(waker) = self.waker.borrow().as_ref() {
            waker();
        }
    }
}

struct LiveTab {
    view: NativeView,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    pending_url: Option<String>,
    pending_scripts: Vec<String>,
    pending_find: Option<PendingFind>,
    pending_print: bool,
    creating: bool,
    visible: bool,
}

#[derive(Clone, Debug)]
enum PendingFind {
    Start(String),
    Next,
    Previous,
    Stop,
}

/// WebView2 engine hosted in Rune [`NativeView`] slots.
pub struct WebView2Engine {
    env: ICoreWebView2Environment,
    tabs: HashMap<TabId, LiveTab>,
    focused: Option<TabId>,
    shared: Rc<Shared>,
    pending_create: Vec<(
        TabId,
        mpsc::Receiver<Result<ICoreWebView2Controller, String>>,
    )>,
}

impl WebView2Engine {
    /// Create the shared WebView2 environment. Call on the UI thread before `rune::run`.
    pub fn try_new(adblocker: Arc<AdBlocker>) -> Result<Self, String> {
        // SAFETY: COM initialization is required on this UI thread before WebView2.
        // A null reserved pointer is the documented argument.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK and S_FALSE mean this thread can use COM. RPC_E_CHANGED_MODE means
        // COM is already initialized with a different apartment; environment
        // creation reports that failure.
        if com.is_err() && com != RPC_E_CHANGED_MODE {
            return Err(format!("COM initialize: {com:?}"));
        }
        let env = create_environment().map_err(|e| format!("WebView2 environment: {e}"))?;
        Ok(Self {
            env,
            tabs: HashMap::new(),
            focused: None,
            shared: Rc::new(Shared {
                events: RefCell::new(Vec::new()),
                waker: RefCell::new(None),
                adblocker: RefCell::new(adblocker),
                blocked: RefCell::new(HashMap::new()),
                page_url: RefCell::new(HashMap::new()),
                cosmetic_ids: RefCell::new(HashMap::new()),
                font_ids: RefCell::new(HashMap::new()),
                context_menus: RefCell::new(HashMap::new()),
                zoom_factor: RefCell::new(1.0),
                font_size_percent: RefCell::new(100),
                https_only: RefCell::new(false),
                block_popups: RefCell::new(false),
                download_dir: RefCell::new(None),
                ask_download_save_as: RefCell::new(false),
                tracking_prevention_level: RefCell::new(TrackingPreventionLevel::Balanced),
                pending_clear_cookies: RefCell::new(false),
                pending_clear_browsing_data: RefCell::new(false),
                cookies_cleared: RefCell::new(0),
                browsing_data_cleared: RefCell::new(0),
                prints_requested: RefCell::new(0),
                next_download_id: RefCell::new(1),
                download_ops: RefCell::new(HashMap::new()),
                paused_downloads: RefCell::new(HashSet::new()),
            }),
            pending_create: Vec::new(),
        })
    }

    fn start_create(&mut self, tab: TabId) {
        let Some(hwnd) = self.tabs.get(&tab).and_then(|t| hwnd_of(&t.view)) else {
            return;
        };
        if let Some(live) = self.tabs.get_mut(&tab) {
            if live.creating || live.controller.is_some() {
                return;
            }
            live.creating = true;
        }
        let (tx, rx) = mpsc::channel();
        let wake = Rc::clone(&self.shared);
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |error_code, controller| {
                let result = (|| {
                    error_code?;
                    controller.ok_or_else(|| {
                        windows::core::Error::from_hresult(windows::core::HRESULT(
                            0x8000_4005u32 as i32,
                        ))
                    })
                })()
                .map_err(|e| e.to_string());
                if tx.send(result).is_err() {
                    // The engine dropped the receiver while this callback was in flight.
                }
                wake.wake();
                Ok(())
            },
        ));
        // SAFETY: `self.env` is the live environment created on this UI thread, and
        // `hwnd` came from a tab `NativeView` that is currently in a window.
        let started = unsafe { self.env.CreateCoreWebView2Controller(hwnd, &handler) };
        if let Err(err) = started {
            if let Some(live) = self.tabs.get_mut(&tab) {
                live.creating = false;
            }
            self.shared.push(EngineEvent::Error {
                tab: Some(tab),
                message: format!("WebView2 controller: {err}"),
            });
            return;
        }
        self.pending_create.push((tab, rx));
    }

    fn finish_creates(&mut self) {
        let mut still = Vec::new();
        let pending = std::mem::take(&mut self.pending_create);
        for (tab, rx) in pending {
            match rx.try_recv() {
                Ok(Ok(controller)) => {
                    if let Err(err) = self.bind_controller(tab, controller) {
                        self.shared.push(EngineEvent::Error {
                            tab: Some(tab),
                            message: err,
                        });
                    }
                }
                Ok(Err(err)) => {
                    if let Some(live) = self.tabs.get_mut(&tab) {
                        live.creating = false;
                    }
                    self.shared.push(EngineEvent::Error {
                        tab: Some(tab),
                        message: err,
                    });
                }
                Err(mpsc::TryRecvError::Empty) => still.push((tab, rx)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    if let Some(live) = self.tabs.get_mut(&tab) {
                        live.creating = false;
                    }
                }
            }
        }
        self.pending_create = still;
    }

    fn bind_controller(
        &mut self,
        tab: TabId,
        controller: ICoreWebView2Controller,
    ) -> Result<(), String> {
        // SAFETY: `controller` was just delivered by CreateCoreWebView2Controller
        // on this UI thread and remains valid for the call.
        let webview = unsafe { controller.CoreWebView2() }.map_err(|e| e.to_string())?;
        // SAFETY: `webview` was obtained from `controller` above and is used only
        // on this UI thread for the rest of bind.
        unsafe {
            if let Ok(settings) = webview.Settings() {
                if settings.SetIsStatusBarEnabled(false).is_err() {
                    // Status bar visibility is cosmetic; the WebView2 default remains.
                }
                if settings.SetAreDefaultContextMenusEnabled(true).is_err() {
                    // Default menus stay at the runtime default if this call fails.
                }
                if settings.SetIsZoomControlEnabled(true).is_err() {
                    // Zoom control stays at the runtime default if this call fails.
                }
                settings
                    .SetIsWebMessageEnabled(true)
                    .map_err(|e| e.to_string())?;
            }
            webview
                .AddWebResourceRequestedFilter(
                    &HSTRING::from("*"),
                    webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                )
                .map_err(|e| e.to_string())?;
        }
        self.wire_events(tab, &webview)?;
        if let Some(live) = self.tabs.get_mut(&tab) {
            live.creating = false;
            live.view.set_occupied(true);
            resize_controller(&controller, &live.view);
            let visible = live.visible && self.focused == Some(tab);
            // SAFETY: `controller` is the live controller for this tab on the UI thread.
            unsafe {
                if controller.SetIsVisible(visible).is_err() {
                    // Visibility is retried on the next layout pass.
                }
            }
            apply_zoom(&controller, *self.shared.zoom_factor.borrow());
            apply_tracking_prevention(&webview, *self.shared.tracking_prevention_level.borrow());
            apply_pending_data_clears(&webview, &self.shared);
            live.controller = Some(controller);
            live.webview = Some(webview.clone());
            if let Some(url) = live.pending_url.take() {
                navigate(&webview, &url);
            }
            let scripts = std::mem::take(&mut live.pending_scripts);
            for script in scripts {
                execute_script(&webview, &script);
            }
            if let Some(pending) = live.pending_find.take() {
                apply_find(&webview, &self.env, tab, pending, &self.shared);
            }
            if live.pending_print {
                live.pending_print = false;
                apply_print(&webview, tab, &self.shared);
            }
        }
        Ok(())
    }

    fn wire_events(&self, tab: TabId, webview: &ICoreWebView2) -> Result<(), String> {
        let shared = Rc::clone(&self.shared);
        let env = self.env.clone();

        // SAFETY: `webview` is the live ICoreWebView2 for this tab, owned by the
        // engine on the UI thread. Event handlers run on that same thread and only
        // touch COM interfaces passed into the callback.
        unsafe {
            let mut token = 0i64;
            let res_shared = Rc::clone(&shared);
            webview
                .add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                        let Some(args) = args else { return Ok(()) };
                        handle_resource(tab, sender.as_ref(), &args, &env, &res_shared)
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let nav_shared = Rc::clone(&shared);
            webview
                .add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                        let Some(args) = args else { return Ok(()) };
                        let url = uri_of(|| {
                            let mut uri = PWSTR::null();
                            args.Uri(&mut uri)?;
                            Ok(uri)
                        });
                        if should_block_http_navigation(*nav_shared.https_only.borrow(), &url) {
                            if args.SetCancel(true).is_err() {
                                // The Error event still tells the UI the navigation was blocked.
                            }
                            nav_shared.push(EngineEvent::Error {
                                tab: Some(tab),
                                message: format!("HTTPS-only blocked {url}"),
                            });
                            return Ok(());
                        }
                        nav_shared.page_url.borrow_mut().insert(tab.0, url.clone());
                        nav_shared.push(EngineEvent::LoadingChanged { tab, loading: true });
                        nav_shared.push(EngineEvent::ProgressChanged {
                            tab,
                            progress: 0.15,
                        });
                        if !url.is_empty() {
                            if let Some(webview) = sender.as_ref() {
                                inject_cosmetic_on_create(
                                    tab,
                                    webview,
                                    &url,
                                    Rc::clone(&nav_shared),
                                );
                                inject_font_on_create(tab, webview, Rc::clone(&nav_shared));
                            }
                            nav_shared.push(EngineEvent::UrlChanged { tab, url });
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let done_shared = Rc::clone(&shared);
            webview
                .add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |sender, _args| {
                        done_shared.push(EngineEvent::LoadingChanged {
                            tab,
                            loading: false,
                        });
                        done_shared.push(EngineEvent::ProgressChanged { tab, progress: 1.0 });
                        if let Some(webview) = sender {
                            emit_history(tab, &webview, &done_shared);
                            let url = source_of(&webview);
                            if !url.is_empty() {
                                done_shared.page_url.borrow_mut().insert(tab.0, url.clone());
                                done_shared.push(EngineEvent::UrlChanged {
                                    tab,
                                    url: url.clone(),
                                });
                                let script = done_shared.adblocker.borrow().cosmetic_script(&url);
                                if !script.is_empty()
                                    && webview
                                        .ExecuteScript(
                                            &HSTRING::from(script),
                                            &ExecuteScriptCompletedHandler::create(Box::new(
                                                |_, _| Ok(()),
                                            )),
                                        )
                                        .is_err()
                                {
                                    // Cosmetic injection is best-effort after navigation.
                                }
                            }
                            let title = title_of(&webview);
                            if !title.is_empty() {
                                done_shared.push(EngineEvent::TitleChanged { tab, title });
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let src_shared = Rc::clone(&shared);
            webview
                .add_SourceChanged(
                    &SourceChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(webview) = sender {
                            let url = source_of(&webview);
                            if !url.is_empty() {
                                src_shared.page_url.borrow_mut().insert(tab.0, url.clone());
                                src_shared.push(EngineEvent::UrlChanged { tab, url });
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let title_shared = Rc::clone(&shared);
            webview
                .add_DocumentTitleChanged(
                    &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(webview) = sender {
                            let title = title_of(&webview);
                            title_shared.push(EngineEvent::TitleChanged { tab, title });
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let hist_shared = Rc::clone(&shared);
            webview
                .add_HistoryChanged(
                    &HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(webview) = sender {
                            emit_history(tab, &webview, &hist_shared);
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let win_shared = Rc::clone(&shared);
            webview
                .add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let url = uri_of(|| {
                            let mut uri = PWSTR::null();
                            args.Uri(&mut uri)?;
                            Ok(uri)
                        });
                        if args.SetHandled(true).is_err() {
                            // The host still opens the URL in a new tab below.
                        }
                        let mut user_initiated = BOOL(0);
                        if args.IsUserInitiated(&mut user_initiated).is_err() {
                            // Treat a failed query as user-initiated so a click still opens a tab.
                            user_initiated = BOOL(1);
                        }
                        if should_open_new_tab(
                            *win_shared.block_popups.borrow(),
                            user_initiated.as_bool(),
                        ) && !url.is_empty()
                        {
                            win_shared.push(EngineEvent::NewTabRequested { url });
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let msg_shared = Rc::clone(&shared);
            webview
                .add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let json = uri_of(|| {
                            let mut message = PWSTR::null();
                            args.WebMessageAsJson(&mut message)?;
                            Ok(message)
                        });
                        if !json.is_empty() {
                            msg_shared.push(EngineEvent::WebMessage { tab, json });
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            let fs_shared = Rc::clone(&shared);
            webview
                .add_ContainsFullScreenElementChanged(
                    &ContainsFullScreenElementChangedEventHandler::create(Box::new(
                        move |sender, _| {
                            let mut active = BOOL(0);
                            if let Some(webview) = sender
                                && webview.ContainsFullScreenElement(&mut active).is_err()
                            {
                                // Leave `active` at the default (false) when the query fails.
                            }
                            fs_shared.push(EngineEvent::FullscreenChanged {
                                tab,
                                active: active.as_bool(),
                            });
                            Ok(())
                        },
                    )),
                    &mut token,
                )
                .map_err(|e| e.to_string())?;

            // DownloadStarting lives on ICoreWebView2_4 (per webview, not the environment).
            if let Ok(webview4) = webview.clone().cast::<ICoreWebView2_4>() {
                let dl_shared = Rc::clone(&shared);
                let dl_hwnd = self.tabs.get(&tab).and_then(|live| hwnd_of(&live.view));
                webview4
                    .add_DownloadStarting(
                        &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                            let Some(args) = args else { return Ok(()) };
                            apply_download_start(&args, &dl_shared, dl_hwnd);
                            if !download_is_cancelled(&args) {
                                track_download(tab, &args, &dl_shared);
                            }
                            Ok(())
                        })),
                        &mut token,
                    )
                    .map_err(|e| e.to_string())?;
            }

            // Find lives on ICoreWebView2_28; older runtimes skip find-in-page.
            if let Ok(webview28) = webview.clone().cast::<ICoreWebView2_28>()
                && let Ok(find) = webview28.Find()
            {
                wire_find_events(tab, &find, Rc::clone(&shared))?;
            }

            // ContextMenuRequested lives on ICoreWebView2_11; older runtimes skip
            // custom entries and keep the default menu.
            if let Ok(webview11) = webview.clone().cast::<ICoreWebView2_11>() {
                let menu_shared = Rc::clone(&shared);
                let menu_env = self.env.clone();
                webview11
                    .add_ContextMenuRequested(
                        &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                            let Some(args) = args else { return Ok(()) };
                            add_context_menu_items(tab, &args, &menu_env, &menu_shared);
                            Ok(())
                        })),
                        &mut token,
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn sync_layout(&mut self) {
        for (id, live) in &self.tabs {
            let Some(controller) = live.controller.as_ref() else {
                continue;
            };
            resize_controller(controller, &live.view);
            let visible = live.visible && self.focused == Some(*id) && live.view.in_window();
            // SAFETY: `controller` is the live controller stored for this tab on the UI thread.
            unsafe {
                if controller.SetIsVisible(visible).is_err() {
                    // Visibility is retried on the next layout pass.
                }
            }
        }
    }
}

impl BrowserEngine for WebView2Engine {
    fn set_waker(&mut self, waker: Waker) {
        *self.shared.waker.borrow_mut() = Some(waker);
    }

    fn set_adblocker(&mut self, adblocker: Arc<AdBlocker>) {
        *self.shared.adblocker.borrow_mut() = adblocker;
    }

    fn attach_tab(&mut self, tab: TabId, view: &NativeView) {
        self.tabs.entry(tab).or_insert_with(|| LiveTab {
            view: view.clone(),
            controller: None,
            webview: None,
            pending_url: None,
            pending_scripts: Vec::new(),
            pending_find: None,
            pending_print: false,
            creating: false,
            visible: false,
        });
        if view.in_window() {
            self.start_create(tab);
        }
    }

    fn send(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::Navigate { tab, url } => {
                if let Some(live) = self.tabs.get_mut(&tab) {
                    if let Some(webview) = live.webview.clone() {
                        navigate(&webview, &url);
                    } else {
                        live.pending_url = Some(url);
                    }
                }
            }
            EngineCommand::Back { tab } => {
                if let Some(webview) = self.webview(tab) {
                    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
                    unsafe {
                        if webview.GoBack().is_err() {
                            // History navigation is best-effort; the current page stays put.
                        }
                    }
                }
            }
            EngineCommand::Forward { tab } => {
                if let Some(webview) = self.webview(tab) {
                    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
                    unsafe {
                        if webview.GoForward().is_err() {
                            // History navigation is best-effort; the current page stays put.
                        }
                    }
                }
            }
            EngineCommand::Reload { tab } => {
                if let Some(webview) = self.webview(tab) {
                    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
                    unsafe {
                        if webview.Reload().is_err() {
                            // Reload is best-effort; the current document stays loaded.
                        }
                    }
                }
            }
            EngineCommand::Stop { tab } => {
                if let Some(webview) = self.webview(tab) {
                    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
                    unsafe {
                        if webview.Stop().is_err() {
                            // Stop is best-effort if no navigation is in flight.
                        }
                    }
                }
            }
            EngineCommand::CloseTab { tab } => {
                if let Some(live) = self.tabs.remove(&tab)
                    && let Some(controller) = live.controller
                {
                    // SAFETY: `controller` was owned by this tab and is closed on the UI thread.
                    unsafe {
                        if controller.Close().is_err() {
                            // The tab is already removed from the engine map.
                        }
                    }
                }
                if self.focused == Some(tab) {
                    self.focused = None;
                }
                self.shared.blocked.borrow_mut().remove(&tab.0);
                self.shared.page_url.borrow_mut().remove(&tab.0);
                self.shared.cosmetic_ids.borrow_mut().remove(&tab.0);
                self.shared.font_ids.borrow_mut().remove(&tab.0);
                self.shared.context_menus.borrow_mut().remove(&tab.0);
            }
            EngineCommand::FocusTab { tab } => {
                self.focused = Some(tab);
                for (id, live) in &mut self.tabs {
                    live.visible = *id == tab;
                }
            }
            EngineCommand::SetVisible { tab, visible } => {
                if let Some(live) = self.tabs.get_mut(&tab) {
                    live.visible = visible;
                }
            }
            EngineCommand::ExecuteScript { tab, script } => {
                if let Some(live) = self.tabs.get_mut(&tab) {
                    if let Some(webview) = live.webview.clone() {
                        execute_script(&webview, &script);
                    } else {
                        live.pending_scripts.push(script);
                    }
                }
            }
            EngineCommand::SetContextMenuItems { tab, items } => {
                self.shared.context_menus.borrow_mut().insert(tab.0, items);
            }
            EngineCommand::FindStart { tab, query } => {
                self.dispatch_find(tab, PendingFind::Start(query));
            }
            EngineCommand::FindNext { tab } => {
                self.dispatch_find(tab, PendingFind::Next);
            }
            EngineCommand::FindPrevious { tab } => {
                self.dispatch_find(tab, PendingFind::Previous);
            }
            EngineCommand::FindStop { tab } => {
                self.dispatch_find(tab, PendingFind::Stop);
            }
            EngineCommand::Print { tab } => {
                self.dispatch_print(tab);
            }
            EngineCommand::PauseDownload { id } => {
                self.pause_download(id);
            }
            EngineCommand::ResumeDownload { id } => {
                self.resume_download(id);
            }
            EngineCommand::CancelDownload { id } => {
                self.cancel_download(id);
            }
        }
    }

    fn poll(&mut self) {
        self.finish_creates();
        let pending: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|(_, live)| {
                live.controller.is_none() && !live.creating && live.view.in_window()
            })
            .map(|(id, _)| *id)
            .collect();
        for tab in pending {
            self.start_create(tab);
        }
        self.sync_layout();
    }

    fn drain_events(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut *self.shared.events.borrow_mut())
    }

    fn needs_frame(&self) -> bool {
        !self.pending_create.is_empty()
            || self.tabs.values().any(|live| {
                live.controller.is_none()
                    && (live.creating
                        || live.pending_url.is_some()
                        || live.pending_find.is_some()
                        || live.pending_print
                        || live.view.in_window())
            })
    }

    fn set_zoom_factor(&mut self, factor: f64) {
        *self.shared.zoom_factor.borrow_mut() = factor;
        for live in self.tabs.values() {
            if let Some(controller) = live.controller.as_ref() {
                apply_zoom(controller, factor);
            }
        }
    }

    fn set_font_size_percent(&mut self, percent: u16) {
        *self.shared.font_size_percent.borrow_mut() = percent;
        let script = font_size_script(percent);
        if script.is_empty() {
            return;
        }
        for live in self.tabs.values() {
            if let Some(webview) = live.webview.as_ref() {
                execute_script(webview, &script);
            }
        }
    }

    fn set_https_only(&mut self, enabled: bool) {
        *self.shared.https_only.borrow_mut() = enabled;
    }

    fn set_block_popups(&mut self, enabled: bool) {
        *self.shared.block_popups.borrow_mut() = enabled;
    }

    fn set_download_dir(&mut self, dir: Option<PathBuf>) {
        *self.shared.download_dir.borrow_mut() = dir;
    }

    fn set_ask_download_save_as(&mut self, enabled: bool) {
        *self.shared.ask_download_save_as.borrow_mut() = enabled;
    }

    fn set_tracking_prevention_level(&mut self, level: TrackingPreventionLevel) {
        *self.shared.tracking_prevention_level.borrow_mut() = level;
        for live in self.tabs.values() {
            if let Some(webview) = live.webview.as_ref() {
                apply_tracking_prevention(webview, level);
            }
        }
    }

    fn clear_cookies(&mut self) {
        bump_count(&self.shared.cookies_cleared);
        if let Some(webview) = self.first_webview() {
            apply_clear_cookies(&webview);
            *self.shared.pending_clear_cookies.borrow_mut() = false;
        } else {
            *self.shared.pending_clear_cookies.borrow_mut() = true;
        }
    }

    fn clear_browsing_data(&mut self) {
        bump_count(&self.shared.browsing_data_cleared);
        bump_count(&self.shared.cookies_cleared);
        if let Some(webview) = self.first_webview() {
            apply_clear_browsing_data(&webview);
            *self.shared.pending_clear_cookies.borrow_mut() = false;
            *self.shared.pending_clear_browsing_data.borrow_mut() = false;
        } else {
            *self.shared.pending_clear_browsing_data.borrow_mut() = true;
        }
    }

    fn zoom_factor(&self) -> f64 {
        *self.shared.zoom_factor.borrow()
    }

    fn font_size_percent(&self) -> u16 {
        *self.shared.font_size_percent.borrow()
    }

    fn https_only(&self) -> bool {
        *self.shared.https_only.borrow()
    }

    fn block_popups(&self) -> bool {
        *self.shared.block_popups.borrow()
    }

    fn download_dir(&self) -> Option<PathBuf> {
        self.shared.download_dir.borrow().clone()
    }

    fn ask_download_save_as(&self) -> bool {
        *self.shared.ask_download_save_as.borrow()
    }

    fn tracking_prevention_level(&self) -> TrackingPreventionLevel {
        *self.shared.tracking_prevention_level.borrow()
    }

    fn cookies_cleared(&self) -> u32 {
        *self.shared.cookies_cleared.borrow()
    }

    fn browsing_data_cleared(&self) -> u32 {
        *self.shared.browsing_data_cleared.borrow()
    }

    fn prints_requested(&self) -> u32 {
        *self.shared.prints_requested.borrow()
    }
}

impl WebView2Engine {
    fn dispatch_find(&mut self, tab: TabId, pending: PendingFind) {
        if let Some(live) = self.tabs.get_mut(&tab) {
            if let Some(webview) = live.webview.clone() {
                apply_find(&webview, &self.env, tab, pending, &self.shared);
            } else {
                live.pending_find = Some(match (live.pending_find.take(), pending) {
                    (_, PendingFind::Stop) => PendingFind::Stop,
                    (
                        Some(PendingFind::Start(query)),
                        PendingFind::Next | PendingFind::Previous,
                    ) => PendingFind::Start(query),
                    (_, next) => next,
                });
            }
        }
    }

    fn dispatch_print(&mut self, tab: TabId) {
        let next = self.shared.prints_requested.borrow().saturating_add(1);
        *self.shared.prints_requested.borrow_mut() = next;
        if let Some(live) = self.tabs.get_mut(&tab) {
            if let Some(webview) = live.webview.clone() {
                apply_print(&webview, tab, &self.shared);
            } else {
                live.pending_print = true;
            }
        }
    }

    fn pause_download(&self, id: u64) {
        let Some((tab, operation)) = self.shared.download_ops.borrow().get(&id).cloned() else {
            return;
        };
        // SAFETY: `operation` is a live download retained from DownloadStarting on the UI thread.
        unsafe {
            if operation.Pause().is_err() {
                return;
            }
        }
        self.shared.paused_downloads.borrow_mut().insert(id);
        emit_download(tab, id, &operation, &self.shared);
    }

    fn resume_download(&self, id: u64) {
        let Some((tab, operation)) = self.shared.download_ops.borrow().get(&id).cloned() else {
            return;
        };
        let mut can_resume = BOOL(0);
        // SAFETY: `operation` is a live download retained from DownloadStarting on the UI thread.
        unsafe {
            if operation.CanResume(&mut can_resume).is_err() || !can_resume.as_bool() {
                return;
            }
            if operation.Resume().is_err() {
                return;
            }
        }
        self.shared.paused_downloads.borrow_mut().remove(&id);
        emit_download(tab, id, &operation, &self.shared);
    }

    fn cancel_download(&self, id: u64) {
        let Some((tab, operation)) = self.shared.download_ops.borrow().get(&id).cloned() else {
            return;
        };
        // SAFETY: `operation` is a live download retained from DownloadStarting on the UI thread.
        unsafe {
            if operation.Cancel().is_err() {
                return;
            }
        }
        self.shared.paused_downloads.borrow_mut().remove(&id);
        emit_download(tab, id, &operation, &self.shared);
    }

    fn webview(&self, tab: TabId) -> Option<ICoreWebView2> {
        self.tabs.get(&tab).and_then(|t| t.webview.clone())
    }

    fn first_webview(&self) -> Option<ICoreWebView2> {
        self.tabs.values().find_map(|live| live.webview.clone())
    }
}

fn create_environment() -> Result<ICoreWebView2Environment, String> {
    let (tx, rx) = mpsc::channel();
    let data = user_data_dir();
    let folder = HSTRING::from(data.to_string_lossy().as_ref());
    // SAFETY: called on the UI thread after COM init. `folder` is a live HSTRING
    // for the duration of the call, and the completed handler owns `tx`.
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &folder,
            None,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |error_code, environment| {
                    let result = (|| {
                        error_code?;
                        environment.ok_or_else(|| {
                            windows::core::Error::from_hresult(windows::core::HRESULT(
                                0x8000_4005u32 as i32,
                            ))
                        })
                    })();
                    if tx.send(result).is_err() {
                        // The waiter dropped the receiver after giving up on the environment.
                    }
                    Ok(())
                },
            )),
        )
        .map_err(|e| e.to_string())?;
    }
    webview2_com::wait_with_pump(rx)
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

fn user_data_dir() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = root.join("rune-browser").join("webview2");
    if let Err(_err) = std::fs::create_dir_all(&dir) {
        // Environment creation reports a missing or unwritable user-data folder.
    }
    dir
}

fn hwnd_of(view: &NativeView) -> Option<HWND> {
    let handle = view.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win) => Some(HWND(win.hwnd.get() as *mut _)),
        _ => None,
    }
}

fn resize_controller(controller: &ICoreWebView2Controller, view: &NativeView) {
    let Some(hwnd) = hwnd_of(view) else { return };
    let mut rect = RECT::default();
    // SAFETY: `hwnd` is the live Win32 handle of the tab NativeView, and
    // `controller` is the WebView2 controller hosted in that view.
    unsafe {
        if GetClientRect(hwnd, &mut rect).is_err() {
            // Keep the default rect; SetBounds still runs with those values.
        }
        if controller.SetBounds(rect).is_err() {
            // Bounds are retried on the next layout pass.
        }
    }
}

fn apply_zoom(controller: &ICoreWebView2Controller, factor: f64) {
    // SAFETY: `controller` is a live ICoreWebView2Controller on the UI thread.
    unsafe {
        if controller.SetZoomFactor(factor).is_err() {
            // Zoom stays at the runtime default if this call fails.
        }
    }
}

fn tracking_prevention_com_level(
    level: TrackingPreventionLevel,
) -> COREWEBVIEW2_TRACKING_PREVENTION_LEVEL {
    match level {
        TrackingPreventionLevel::None => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        TrackingPreventionLevel::Basic => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
        TrackingPreventionLevel::Balanced => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        TrackingPreventionLevel::Strict => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
    }
}

fn apply_tracking_prevention(webview: &ICoreWebView2, level: TrackingPreventionLevel) {
    let Ok(webview13) = webview.clone().cast::<ICoreWebView2_13>() else {
        // Older runtimes keep the default Balanced tracking prevention.
        return;
    };
    // SAFETY: `webview13` is a live ICoreWebView2_13 on the UI thread.
    let Ok(profile) = (unsafe { webview13.Profile() }) else {
        return;
    };
    let Ok(profile3) = profile.cast::<ICoreWebView2Profile3>() else {
        return;
    };
    // SAFETY: `profile3` is a live ICoreWebView2Profile3 on the UI thread.
    unsafe {
        if profile3
            .SetPreferredTrackingPreventionLevel(tracking_prevention_com_level(level))
            .is_err()
        {
            // Tracking prevention stays at the runtime default if this call fails.
        }
    }
}

fn browsing_data_kinds() -> COREWEBVIEW2_BROWSING_DATA_KINDS {
    COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES
        | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY
        | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL
        | COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE
        | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY
        | COREWEBVIEW2_BROWSING_DATA_KINDS_SERVICE_WORKERS
}

fn cookie_manager(webview: &ICoreWebView2) -> Option<ICoreWebView2CookieManager> {
    let webview2 = webview.clone().cast::<ICoreWebView2_2>().ok()?;
    // SAFETY: `webview2` is a live ICoreWebView2_2 on the UI thread.
    unsafe { webview2.CookieManager().ok() }
}

fn delete_all_cookies(webview: &ICoreWebView2) {
    let Some(manager) = cookie_manager(webview) else {
        return;
    };
    // SAFETY: `manager` is the live CookieManager for this profile on the UI thread.
    unsafe {
        if manager.DeleteAllCookies().is_err() {
            // Cookies stay until a later clear if this call fails.
        }
    }
}

fn profile2(webview: &ICoreWebView2) -> Option<ICoreWebView2Profile2> {
    let webview13 = webview.clone().cast::<ICoreWebView2_13>().ok()?;
    // SAFETY: `webview13` is a live ICoreWebView2_13 on the UI thread.
    let profile = unsafe { webview13.Profile().ok()? };
    profile.cast::<ICoreWebView2Profile2>().ok()
}

fn clear_browsing_data_kinds(webview: &ICoreWebView2, kinds: COREWEBVIEW2_BROWSING_DATA_KINDS) {
    let Some(profile2) = profile2(webview) else {
        return;
    };
    // SAFETY: `profile2` is a live ICoreWebView2Profile2 on the UI thread. The
    // completed handler is owned by WebView2 until the clear finishes.
    unsafe {
        if profile2
            .ClearBrowsingData(
                kinds,
                &ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))),
            )
            .is_err()
        {
            // Browsing data stays until a later clear if this call fails.
        }
    }
}

fn apply_clear_cookies(webview: &ICoreWebView2) {
    delete_all_cookies(webview);
    clear_browsing_data_kinds(webview, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES);
}

fn apply_clear_browsing_data(webview: &ICoreWebView2) {
    delete_all_cookies(webview);
    clear_browsing_data_kinds(webview, browsing_data_kinds());
}

fn bump_count(counter: &RefCell<u32>) {
    let mut count = counter.borrow_mut();
    *count = count.saturating_add(1);
}

fn apply_pending_data_clears(webview: &ICoreWebView2, shared: &Shared) {
    if *shared.pending_clear_browsing_data.borrow() {
        apply_clear_browsing_data(webview);
        *shared.pending_clear_browsing_data.borrow_mut() = false;
        *shared.pending_clear_cookies.borrow_mut() = false;
        return;
    }
    if *shared.pending_clear_cookies.borrow() {
        apply_clear_cookies(webview);
        *shared.pending_clear_cookies.borrow_mut() = false;
    }
}

fn apply_download_start(
    args: &ICoreWebView2DownloadStartingEventArgs,
    shared: &Shared,
    owner: Option<HWND>,
) {
    // SAFETY: `args` is the live DownloadStarting args delivered on the UI thread.
    let suggested = unsafe {
        uri_of(|| {
            let mut path = PWSTR::null();
            args.ResultFilePath(&mut path)?;
            Ok(path)
        })
    };
    let dir = shared.download_dir.borrow().clone();
    let plan = plan_download_start(
        *shared.ask_download_save_as.borrow(),
        dir.as_deref(),
        &suggested,
    );
    match plan {
        DownloadStartPlan::Default => {}
        DownloadStartPlan::AutoSave(dest) => set_download_path(args, &dest),
        DownloadStartPlan::Ask {
            file_name,
            initial_dir,
        } => {
            // SAFETY: `args` is the live DownloadStarting args on the UI thread.
            let deferral = unsafe { args.GetDeferral().ok() };
            let initial = initial_dir.or_else(system_downloads_dir);
            match pick_save_path(owner, &file_name, initial.as_deref()) {
                SavePick::Path(path) => {
                    set_download_handled(args);
                    set_download_path(args, &path);
                }
                SavePick::Cancelled => {
                    set_download_handled(args);
                    // SAFETY: `args` is the live DownloadStarting args on the UI thread.
                    unsafe {
                        if args.SetCancel(true).is_err() {
                            // The download may still surface in the default UI if cancel fails.
                        }
                    }
                }
                SavePick::Failed => {
                    if let Some(dir) = dir.as_deref() {
                        set_download_path(args, &crate::dedupe_download_path(dir, &file_name));
                    }
                }
            }
            if let Some(deferral) = deferral {
                // SAFETY: `deferral` was returned by GetDeferral on these args.
                unsafe {
                    if deferral.Complete().is_err() {
                        // WebView2 continues the download if Complete fails.
                    }
                }
            }
        }
    }
}

fn download_is_cancelled(args: &ICoreWebView2DownloadStartingEventArgs) -> bool {
    let mut cancel = BOOL(0);
    // SAFETY: `args` is the live DownloadStarting args on the UI thread.
    unsafe {
        if args.Cancel(&mut cancel).is_err() {
            return false;
        }
    }
    cancel.as_bool()
}

fn track_download(tab: TabId, args: &ICoreWebView2DownloadStartingEventArgs, shared: &Rc<Shared>) {
    // SAFETY: `args` is the live DownloadStarting args on the UI thread.
    let Ok(operation) = (unsafe { args.DownloadOperation() }) else {
        return;
    };
    let id = {
        let next = *shared.next_download_id.borrow();
        *shared.next_download_id.borrow_mut() = next.saturating_add(1);
        next
    };
    emit_download(tab, id, &operation, shared);
    let status = download_status(id, &operation, shared);
    if status != DownloadStatus::InProgress && status != DownloadStatus::Paused {
        return;
    }
    shared
        .download_ops
        .borrow_mut()
        .insert(id, (tab, operation.clone()));
    let state_shared = Rc::clone(shared);
    let mut token = 0i64;
    // SAFETY: `operation` is the live download from DownloadStarting on the UI thread.
    unsafe {
        if operation
            .add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |op, _| {
                    let Some(op) = op else { return Ok(()) };
                    emit_download(tab, id, &op, &state_shared);
                    Ok(())
                })),
                &mut token,
            )
            .is_err()
        {
            // The shelf still shows the start event if completion updates cannot subscribe.
        }
    }
}

fn emit_download(tab: TabId, id: u64, operation: &ICoreWebView2DownloadOperation, shared: &Shared) {
    // SAFETY: `operation` is a live download on the UI thread.
    let url = unsafe {
        uri_of(|| {
            let mut uri = PWSTR::null();
            operation.Uri(&mut uri)?;
            Ok(uri)
        })
    };
    // SAFETY: `operation` is a live download on the UI thread.
    let path = unsafe {
        uri_of(|| {
            let mut result = PWSTR::null();
            operation.ResultFilePath(&mut result)?;
            Ok(result)
        })
    };
    let status = download_status(id, operation, shared);
    if status == DownloadStatus::Completed || status == DownloadStatus::Interrupted {
        shared.download_ops.borrow_mut().remove(&id);
        shared.paused_downloads.borrow_mut().remove(&id);
    }
    shared.push(EngineEvent::DownloadUpdated {
        id,
        tab,
        url,
        path,
        status,
    });
}

fn download_status(
    id: u64,
    operation: &ICoreWebView2DownloadOperation,
    shared: &Shared,
) -> DownloadStatus {
    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
    // SAFETY: `operation` is a live download on the UI thread.
    unsafe {
        if operation.State(&mut state).is_err() {
            return DownloadStatus::InProgress;
        }
    }
    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    let user_paused = if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
        // SAFETY: `operation` is a live download on the UI thread.
        let read_reason = unsafe { operation.InterruptReason(&mut reason).is_ok() };
        read_reason && reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED
    } else {
        false
    };
    map_webview_download_status(
        state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
        user_paused,
        shared.paused_downloads.borrow().contains(&id),
    )
}

fn set_download_path(args: &ICoreWebView2DownloadStartingEventArgs, dest: &Path) {
    if let Some(parent) = dest.parent()
        && let Err(_err) = std::fs::create_dir_all(parent)
    {
        // SetResultFilePath still runs; WebView2 reports a failed download if the folder is missing.
    }
    let dest_text = dest.to_string_lossy();
    // SAFETY: `args` is the live DownloadStarting args; `dest_text` lives for the call.
    unsafe {
        if args
            .SetResultFilePath(&HSTRING::from(dest_text.as_ref()))
            .is_err()
        {
            // Default save location remains if the path cannot be set.
        }
    }
}

fn set_download_handled(args: &ICoreWebView2DownloadStartingEventArgs) {
    // SAFETY: `args` is the live DownloadStarting args on the UI thread.
    unsafe {
        if args.SetHandled(true).is_err() {
            // Default download UI may still appear if Handled cannot be set.
        }
    }
}

enum SavePick {
    Path(PathBuf),
    Cancelled,
    Failed,
}

fn pick_save_path(owner: Option<HWND>, file_name: &str, initial_dir: Option<&Path>) -> SavePick {
    // SAFETY: COM is initialized on this UI thread. The dialog is modal and
    // released when `dialog` drops. Shell item paths are CoTaskMem strings.
    unsafe {
        let dialog: IFileSaveDialog =
            match CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) {
                Ok(dialog) => dialog,
                Err(_) => return SavePick::Failed,
            };
        let options =
            FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR;
        if dialog.SetOptions(options).is_err() {
            // The dialog still opens with the runtime defaults.
        }
        if dialog.SetFileName(&HSTRING::from(file_name)).is_err() {
            // The user can still type a name.
        }
        if dialog.SetTitle(&HSTRING::from("Save download")).is_err() {
            // The default dialog title remains.
        }
        if let Some(dir) = initial_dir {
            let dir_text = dir.to_string_lossy();
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir_text.as_ref()),
                None,
            ) && dialog.SetFolder(&item).is_err()
            {
                // The dialog opens in the last folder if SetFolder fails.
            }
        }
        if let Err(err) = dialog.Show(owner) {
            if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return SavePick::Cancelled;
            }
            return SavePick::Failed;
        }
        let Ok(item) = dialog.GetResult() else {
            return SavePick::Failed;
        };
        match item.GetDisplayName(SIGDN_FILESYSPATH) {
            Ok(path) => match pwstr_to_path(path) {
                Some(path) => SavePick::Path(path),
                None => SavePick::Failed,
            },
            Err(_) => SavePick::Failed,
        }
    }
}

fn system_downloads_dir() -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath allocates a CoTaskMem PWSTR that `pwstr_to_path` frees.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        pwstr_to_path(path)
    }
}

fn pwstr_to_path(ptr: PWSTR) -> Option<PathBuf> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is a CoTaskMem PWSTR from a Shell API on this thread.
    let text = unsafe { ptr.to_string().ok() };
    // SAFETY: `ptr` was allocated by the Shell API and is freed once here.
    unsafe {
        CoTaskMemFree(Some(ptr.0 as *const _));
    }
    text.filter(|text| !text.is_empty()).map(PathBuf::from)
}

fn navigate(webview: &ICoreWebView2, url: &str) {
    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
    unsafe {
        if webview.Navigate(&HSTRING::from(url)).is_err() {
            // Navigation failure is reported later through NavigationCompleted.
        }
    }
}

/// Append the tab's registered entries to the native menu being built.
fn add_context_menu_items(
    tab: TabId,
    args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuRequestedEventArgs,
    env: &ICoreWebView2Environment,
    shared: &Rc<Shared>,
) {
    let entries: Vec<ContextMenuEntry> = shared
        .context_menus
        .borrow()
        .get(&tab.0)
        .cloned()
        .unwrap_or_default();
    if entries.is_empty() {
        return;
    }
    // SAFETY: `args` and `env` are the live COM objects delivered with this
    // ContextMenuRequested event on the UI thread.
    unsafe {
        let Ok(menu_items) = args.MenuItems() else {
            return;
        };
        let Ok(env9) = env.clone().cast::<ICoreWebView2Environment9>() else {
            return;
        };
        let mut count = 0u32;
        if menu_items.Count(&mut count).is_err() {
            // Insert at 0 when the current item count cannot be read.
        }
        for entry in entries {
            let label = HSTRING::from(entry.label.as_str());
            let Ok(item) = env9.CreateContextMenuItem(
                &label,
                None::<&IStream>,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
            ) else {
                continue;
            };
            let selected = Rc::clone(shared);
            let id = entry.id.clone();
            let handler = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                selected.push(EngineEvent::ContextMenuItemSelected {
                    tab,
                    id: id.clone(),
                });
                Ok(())
            }));
            let mut token = 0i64;
            if item.add_CustomItemSelected(&handler, &mut token).is_err() {
                // The item can still appear; selection just will not reach the app.
            }
            if menu_items.InsertValueAtIndex(count, &item).is_ok() {
                count += 1;
            }
        }
    }
}

fn wire_find_events(
    tab: TabId,
    find: &ICoreWebView2Find,
    shared: Rc<Shared>,
) -> Result<(), String> {
    let count_shared = Rc::clone(&shared);
    let count_find = find.clone();
    let mut token = 0i64;
    // SAFETY: `find` is the live ICoreWebView2Find for this tab on the UI thread.
    unsafe {
        find.add_MatchCountChanged(
            &FindMatchCountChangedEventHandler::create(Box::new(move |_, _| {
                emit_find_status(tab, &count_find, &count_shared);
                Ok(())
            })),
            &mut token,
        )
        .map_err(|e| e.to_string())?;
        let index_shared = Rc::clone(&shared);
        let index_find = find.clone();
        find.add_ActiveMatchIndexChanged(
            &FindActiveMatchIndexChangedEventHandler::create(Box::new(move |_, _| {
                emit_find_status(tab, &index_find, &index_shared);
                Ok(())
            })),
            &mut token,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn apply_find(
    webview: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    tab: TabId,
    pending: PendingFind,
    shared: &Rc<Shared>,
) {
    let Some(find) = find_session(webview) else {
        shared.push(EngineEvent::Error {
            tab: Some(tab),
            message: "Find in page needs a newer WebView2 runtime.".into(),
        });
        return;
    };
    match pending {
        PendingFind::Start(query) => start_find(&find, env, tab, query, shared),
        PendingFind::Next => {
            // SAFETY: `find` is the live find session for this tab on the UI thread.
            unsafe {
                if find.FindNext().is_err() {
                    // FindNext is best-effort when no session is active.
                }
            }
            emit_find_status(tab, &find, shared);
        }
        PendingFind::Previous => {
            // SAFETY: `find` is the live find session for this tab on the UI thread.
            unsafe {
                if find.FindPrevious().is_err() {
                    // FindPrevious is best-effort when no session is active.
                }
            }
            emit_find_status(tab, &find, shared);
        }
        PendingFind::Stop => {
            // SAFETY: `find` is the live find session for this tab on the UI thread.
            unsafe {
                if find.Stop().is_err() {
                    // Stop is best-effort when no session is active.
                }
            }
            shared.push(EngineEvent::FindResult {
                tab,
                match_count: 0,
                active_index: -1,
            });
        }
    }
}

fn find_session(webview: &ICoreWebView2) -> Option<ICoreWebView2Find> {
    let webview28 = webview.clone().cast::<ICoreWebView2_28>().ok()?;
    // SAFETY: `webview28` is a live ICoreWebView2_28 on the UI thread.
    unsafe { webview28.Find().ok() }
}

fn start_find(
    find: &ICoreWebView2Find,
    env: &ICoreWebView2Environment,
    tab: TabId,
    query: String,
    shared: &Rc<Shared>,
) {
    let query = query.trim().to_string();
    if query.is_empty() {
        apply_find_stop(find, tab, shared);
        return;
    }
    let Ok(env15) = env.clone().cast::<ICoreWebView2Environment15>() else {
        shared.push(EngineEvent::Error {
            tab: Some(tab),
            message: "Find in page needs a newer WebView2 runtime.".into(),
        });
        return;
    };
    // SAFETY: `env15` and `find` are live COM objects on the UI thread. The
    // HSTRING lives for the duration of SetFindTerm / Start.
    unsafe {
        let Ok(options) = env15.CreateFindOptions() else {
            shared.push(EngineEvent::Error {
                tab: Some(tab),
                message: "Find in page could not create search options.".into(),
            });
            return;
        };
        if options.SetFindTerm(&HSTRING::from(query.as_str())).is_err()
            || options.SetIsCaseSensitive(false).is_err()
            || options.SetShouldHighlightAllMatches(true).is_err()
            || options.SetShouldMatchWord(false).is_err()
            || options.SetSuppressDefaultFindDialog(true).is_err()
        {
            shared.push(EngineEvent::Error {
                tab: Some(tab),
                message: "Find in page could not apply search options.".into(),
            });
            return;
        }
        // A new term should start at the first match. Stop first so Start does
        // not continue from the previous session index.
        if find.Stop().is_err() {
            // Stop is best-effort when no session is active.
        }
        let start_shared = Rc::clone(shared);
        let start_find = find.clone();
        let handler = FindStartCompletedHandler::create(Box::new(move |error| {
            if error.is_ok() {
                emit_find_status(tab, &start_find, &start_shared);
            }
            Ok(())
        }));
        if find.Start(&options, &handler).is_err() {
            shared.push(EngineEvent::Error {
                tab: Some(tab),
                message: "Find in page could not start.".into(),
            });
        }
    }
}

fn apply_find_stop(find: &ICoreWebView2Find, tab: TabId, shared: &Shared) {
    // SAFETY: `find` is the live find session for this tab on the UI thread.
    unsafe {
        if find.Stop().is_err() {
            // Stop is best-effort when no session is active.
        }
    }
    shared.push(EngineEvent::FindResult {
        tab,
        match_count: 0,
        active_index: -1,
    });
}

fn emit_find_status(tab: TabId, find: &ICoreWebView2Find, shared: &Shared) {
    let mut match_count = 0i32;
    let mut active_index = -1i32;
    // SAFETY: `find` is the live find session for this tab on the UI thread.
    unsafe {
        if find.MatchCount(&mut match_count).is_err() {
            match_count = 0;
        }
        if find.ActiveMatchIndex(&mut active_index).is_err() {
            active_index = -1;
        }
    }
    shared.push(EngineEvent::FindResult {
        tab,
        match_count,
        active_index,
    });
}

fn apply_print(webview: &ICoreWebView2, tab: TabId, shared: &Shared) {
    let Ok(webview16) = webview.clone().cast::<ICoreWebView2_16>() else {
        shared.push(EngineEvent::Error {
            tab: Some(tab),
            message: "Print needs a newer WebView2 runtime.".into(),
        });
        return;
    };
    // SAFETY: `webview16` is a live ICoreWebView2_16 on the UI thread.
    // ShowPrintUI is a no-op when a print dialog is already open.
    unsafe {
        if webview16
            .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
            .is_err()
        {
            // The dialog is already showing, or the runtime refused this call.
        }
    }
}

fn execute_script(webview: &ICoreWebView2, script: &str) {
    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
    unsafe {
        if webview
            .ExecuteScript(
                &HSTRING::from(script),
                &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
            )
            .is_err()
        {
            // Script injection is best-effort after the document is ready.
        }
    }
}

fn source_of(webview: &ICoreWebView2) -> String {
    uri_of(|| {
        let mut uri = PWSTR::null();
        // SAFETY: `webview` is a live ICoreWebView2; `uri` is a valid out-param.
        unsafe { webview.Source(&mut uri) }?;
        Ok(uri)
    })
}

fn title_of(webview: &ICoreWebView2) -> String {
    uri_of(|| {
        let mut title = PWSTR::null();
        // SAFETY: `webview` is a live ICoreWebView2; `title` is a valid out-param.
        unsafe { webview.DocumentTitle(&mut title) }?;
        Ok(title)
    })
}

fn uri_of(read: impl FnOnce() -> windows::core::Result<PWSTR>) -> String {
    match read() {
        Ok(ptr) if !ptr.is_null() => CoTaskMemPWSTR::from(ptr).to_string(),
        _ => String::new(),
    }
}

fn emit_history(tab: TabId, webview: &ICoreWebView2, shared: &Shared) {
    let mut back = BOOL(0);
    let mut forward = BOOL(0);
    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
    unsafe {
        if webview.CanGoBack(&mut back).is_err() {
            // Leave `back` at the default (false) when the query fails.
        }
        if webview.CanGoForward(&mut forward).is_err() {
            // Leave `forward` at the default (false) when the query fails.
        }
    }
    shared.push(EngineEvent::HistoryChanged {
        tab,
        can_back: back.as_bool(),
        can_forward: forward.as_bool(),
    });
}

fn handle_resource(
    tab: TabId,
    _sender: Option<&ICoreWebView2>,
    args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2WebResourceRequestedEventArgs,
    env: &ICoreWebView2Environment,
    shared: &Shared,
) -> windows::core::Result<()> {
    // SAFETY: `args` and `env` are the live COM objects for this WebResourceRequested
    // event on the UI thread. Request and response pointers stay valid for the call.
    unsafe {
        let request = args.Request()?;
        let url = uri_of(|| {
            let mut uri = PWSTR::null();
            request.Uri(&mut uri)?;
            Ok(uri)
        });
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        if args.ResourceContext(&mut context).is_err() {
            // `context_kind` maps the default context to "other".
        }
        let kind = context_kind(context);
        let source = shared
            .page_url
            .borrow()
            .get(&tab.0)
            .cloned()
            .unwrap_or_else(|| url.clone());
        if shared
            .adblocker
            .borrow()
            .check_request(&url, &source, kind, &adblock::host_of(&source))
            .is_block()
        {
            let response = env.CreateWebResourceResponse(
                None::<&IStream>,
                403,
                &HSTRING::from("Blocked"),
                &HSTRING::from("Content-Type: text/plain"),
            )?;
            args.SetResponse(&response)?;
            let mut blocked = shared.blocked.borrow_mut();
            let count = blocked.entry(tab.0).or_insert(0);
            *count += 1;
            let count = *count;
            drop(blocked);
            shared.push(EngineEvent::AdBlocked { tab, url, count });
        }
    }
    Ok(())
}

/// Cosmetic filters use `AddScriptToExecuteOnDocumentCreated` so they run before page
/// scripts. `EngineCommand::ExecuteScript` is a later, post-commit evaluate and must
/// not replace that document-created path.
fn inject_cosmetic_on_create(tab: TabId, webview: &ICoreWebView2, url: &str, shared: Rc<Shared>) {
    if let Some(prev) = shared.cosmetic_ids.borrow_mut().remove(&tab.0) {
        // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
        unsafe {
            if webview
                .RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(prev))
                .is_err()
            {
                // A stale document-created script is replaced on the next successful add.
            }
        }
    }
    let script = shared.adblocker.borrow().cosmetic_script(url);
    if script.is_empty() {
        return;
    }
    let shared_done = Rc::clone(&shared);
    let handler =
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |error, id| {
            if error.is_ok() && !id.is_empty() {
                shared_done.cosmetic_ids.borrow_mut().insert(tab.0, id);
            }
            Ok(())
        }));
    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
    unsafe {
        if webview
            .AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler)
            .is_err()
        {
            // Cosmetic filters still inject after navigation via ExecuteScript.
        }
    }
}

/// Best-effort root font-size injection. WebView2 has no font-size API, so this
/// runs as a document-created script next to cosmetic filters.
fn inject_font_on_create(tab: TabId, webview: &ICoreWebView2, shared: Rc<Shared>) {
    if let Some(prev) = shared.font_ids.borrow_mut().remove(&tab.0) {
        // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
        unsafe {
            if webview
                .RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(prev))
                .is_err()
            {
                // A stale document-created script is replaced on the next successful add.
            }
        }
    }
    let script = font_size_script(*shared.font_size_percent.borrow());
    if script.is_empty() {
        return;
    }
    let shared_done = Rc::clone(&shared);
    let handler =
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |error, id| {
            if error.is_ok() && !id.is_empty() {
                shared_done.font_ids.borrow_mut().insert(tab.0, id);
            }
            Ok(())
        }));
    // SAFETY: `webview` is the live ICoreWebView2 for this tab on the UI thread.
    unsafe {
        if webview
            .AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler)
            .is_err()
        {
            // Font size still applies on the next successful document-created add.
        }
    }
}

fn context_kind(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xhr",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "fetch",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        _ => "other",
    }
}
