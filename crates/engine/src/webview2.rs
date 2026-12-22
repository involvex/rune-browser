//! Windows WebView2 backend. COM stays on the UI thread.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;

use adblock::AdBlocker;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune::{NativeView, Waker};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST, CreateCoreWebView2EnvironmentWithOptions,
    ICoreWebView2, ICoreWebView2_11, ICoreWebView2Controller, ICoreWebView2Environment,
    ICoreWebView2Environment9,
};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoTaskMemPWSTR,
    ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CustomItemSelectedEventHandler, DocumentTitleChangedEventHandler,
    ExecuteScriptCompletedHandler, HistoryChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, SourceChangedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, IStream};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR};

use crate::{BrowserEngine, ContextMenuEntry, EngineCommand, EngineEvent, TabId};

struct Shared {
    events: RefCell<Vec<EngineEvent>>,
    waker: RefCell<Option<Waker>>,
    adblocker: RefCell<Arc<AdBlocker>>,
    blocked: RefCell<HashMap<u64, u32>>,
    page_url: RefCell<HashMap<u64, String>>,
    cosmetic_ids: RefCell<HashMap<u64, String>>,
    context_menus: RefCell<HashMap<u64, Vec<ContextMenuEntry>>>,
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
    creating: bool,
    visible: bool,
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
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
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
                context_menus: RefCell::new(HashMap::new()),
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
                let _ = tx.send(result);
                wake.wake();
                Ok(())
            },
        ));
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
        let webview = unsafe { controller.CoreWebView2() }.map_err(|e| e.to_string())?;
        unsafe {
            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetAreDefaultContextMenusEnabled(true);
                let _ = settings.SetIsZoomControlEnabled(true);
                let _ = settings.SetIsWebMessageEnabled(true);
            }
            let _ = webview.AddWebResourceRequestedFilter(
                &HSTRING::from("*"),
                webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
        }
        self.wire_events(tab, &webview)?;
        if let Some(live) = self.tabs.get_mut(&tab) {
            live.creating = false;
            live.view.set_occupied(true);
            resize_controller(&controller, &live.view);
            let visible = live.visible && self.focused == Some(tab);
            unsafe {
                let _ = controller.SetIsVisible(visible);
            }
            live.controller = Some(controller);
            live.webview = Some(webview.clone());
            if let Some(url) = live.pending_url.take() {
                navigate(&webview, &url);
            }
            let scripts = std::mem::take(&mut live.pending_scripts);
            for script in scripts {
                execute_script(&webview, &script);
            }
        }
        Ok(())
    }

    fn wire_events(&self, tab: TabId, webview: &ICoreWebView2) -> Result<(), String> {
        let shared = Rc::clone(&self.shared);
        let env = self.env.clone();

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
                                if !script.is_empty() {
                                    let _ = webview.ExecuteScript(
                                        &HSTRING::from(script),
                                        &ExecuteScriptCompletedHandler::create(Box::new(|_, _| {
                                            Ok(())
                                        })),
                                    );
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
                        let _ = args.SetHandled(true);
                        if !url.is_empty() {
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
                            if let Some(webview) = sender {
                                let _ = webview.ContainsFullScreenElement(&mut active);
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
            unsafe {
                let _ = controller.SetIsVisible(visible);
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
                    unsafe {
                        let _ = webview.GoBack();
                    }
                }
            }
            EngineCommand::Forward { tab } => {
                if let Some(webview) = self.webview(tab) {
                    unsafe {
                        let _ = webview.GoForward();
                    }
                }
            }
            EngineCommand::Reload { tab } => {
                if let Some(webview) = self.webview(tab) {
                    unsafe {
                        let _ = webview.Reload();
                    }
                }
            }
            EngineCommand::Stop { tab } => {
                if let Some(webview) = self.webview(tab) {
                    unsafe {
                        let _ = webview.Stop();
                    }
                }
            }
            EngineCommand::CloseTab { tab } => {
                if let Some(live) = self.tabs.remove(&tab)
                    && let Some(controller) = live.controller
                {
                    unsafe {
                        let _ = controller.Close();
                    }
                }
                if self.focused == Some(tab) {
                    self.focused = None;
                }
                self.shared.blocked.borrow_mut().remove(&tab.0);
                self.shared.page_url.borrow_mut().remove(&tab.0);
                self.shared.cosmetic_ids.borrow_mut().remove(&tab.0);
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
                    && (live.creating || live.pending_url.is_some() || live.view.in_window())
            })
    }
}

impl WebView2Engine {
    fn webview(&self, tab: TabId) -> Option<ICoreWebView2> {
        self.tabs.get(&tab).and_then(|t| t.webview.clone())
    }
}

fn create_environment() -> Result<ICoreWebView2Environment, String> {
    let (tx, rx) = mpsc::channel();
    let data = user_data_dir();
    let folder = HSTRING::from(data.to_string_lossy().as_ref());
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
                    let _ = tx.send(result);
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
    let _ = std::fs::create_dir_all(&dir);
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
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
        let _ = controller.SetBounds(rect);
    }
}

fn navigate(webview: &ICoreWebView2, url: &str) {
    unsafe {
        let _ = webview.Navigate(&HSTRING::from(url));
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
    unsafe {
        let Ok(menu_items) = args.MenuItems() else {
            return;
        };
        let Ok(env9) = env.clone().cast::<ICoreWebView2Environment9>() else {
            return;
        };
        let mut count = 0u32;
        let _ = menu_items.Count(&mut count);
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
            let _ = item.add_CustomItemSelected(&handler, &mut token);
            if menu_items.InsertValueAtIndex(count, &item).is_ok() {
                count += 1;
            }
        }
    }
}

fn execute_script(webview: &ICoreWebView2, script: &str) {
    unsafe {
        let _ = webview.ExecuteScript(
            &HSTRING::from(script),
            &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
        );
    }
}

fn source_of(webview: &ICoreWebView2) -> String {
    uri_of(|| {
        let mut uri = PWSTR::null();
        unsafe { webview.Source(&mut uri) }?;
        Ok(uri)
    })
}

fn title_of(webview: &ICoreWebView2) -> String {
    uri_of(|| {
        let mut title = PWSTR::null();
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
    unsafe {
        let _ = webview.CanGoBack(&mut back);
        let _ = webview.CanGoForward(&mut forward);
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
    unsafe {
        let request = args.Request()?;
        let url = uri_of(|| {
            let mut uri = PWSTR::null();
            request.Uri(&mut uri)?;
            Ok(uri)
        });
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        let _ = args.ResourceContext(&mut context);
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
        unsafe {
            let _ = webview.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(prev));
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
    unsafe {
        let _ = webview.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler);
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
