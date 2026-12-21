#![forbid(unsafe_code)]

mod ui;
mod view;

use std::sync::Arc;

use adblock::{host_of, AdBlocker};
use engine::{BrowserEngine, EngineCommand, EngineEvent, MockEngine, TabId};
use rune::{AppSpec, Key, KeyEvent, NativeView, TextEdit, Tx, Waker};

pub use view::view;

pub const TITLE: &str = "Rune Browser";
pub const DEFAULT_HOME: &str = "about:blank";
pub const DEFAULT_SEARCH: &str = "https://duckduckgo.com/?q={}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarPane {
    None,
    Settings,
    History,
    Bookmarks,
}

pub struct TabState {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub address: TextEdit,
    pub loading: bool,
    pub progress: f32,
    pub can_back: bool,
    pub can_forward: bool,
    pub blocked_count: u32,
    pub view: NativeView,
    pub is_new_tab: bool,
}

impl TabState {
    fn new(id: u64) -> Self {
        Self {
            id,
            url: String::new(),
            title: "New tab".into(),
            address: TextEdit::new(""),
            loading: false,
            progress: 0.0,
            can_back: false,
            can_forward: false,
            blocked_count: 0,
            view: NativeView::new(),
            is_new_tab: true,
        }
    }
}

pub struct BrowserSettings {
    pub homepage: TextEdit,
    pub search_engine_url: TextEdit,
    pub adblock_enabled: bool,
    pub paused_hosts: Vec<String>,
    pub block_cosmetic: bool,
}

impl BrowserSettings {
    fn new() -> Self {
        Self {
            homepage: TextEdit::new(DEFAULT_HOME),
            search_engine_url: TextEdit::new(DEFAULT_SEARCH),
            adblock_enabled: true,
            paused_hosts: Vec::new(),
            block_cosmetic: true,
        }
    }
}

pub struct State {
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub next_id: u64,
    pub fullscreen: bool,
    pub shield_open: bool,
    pub pane: SidebarPane,
    pub settings: BrowserSettings,
    pub engine_error: Option<String>,
    pub engine: Box<dyn BrowserEngine>,
    pub adblocker: Arc<AdBlocker>,
}

impl Default for State {
    fn default() -> Self {
        Self::with_engine(
            Box::new(MockEngine::new()),
            Arc::new(AdBlocker::with_starter()),
            None,
        )
    }
}

impl State {
    pub fn with_engine(
        engine: Box<dyn BrowserEngine>,
        adblocker: Arc<AdBlocker>,
        engine_error: Option<String>,
    ) -> Self {
        let mut state = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            fullscreen: false,
            shield_open: false,
            pane: SidebarPane::None,
            settings: BrowserSettings::new(),
            engine_error,
            engine,
            adblocker,
        };
        state.settings.adblock_enabled = state.adblocker.enabled();
        state.settings.block_cosmetic = state.adblocker.cosmetic_enabled();
        state.open_tab(None);
        state
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabState> {
        self.tabs.get_mut(self.active)
    }

    pub fn open_tab(&mut self, url: Option<String>) {
        let id = self.next_id;
        self.next_id += 1;
        let mut tab = TabState::new(id);
        self.engine.attach_tab(TabId(id), &tab.view);
        if let Some(url) = url.filter(|u| !u.is_empty() && u != "about:blank") {
            tab.is_new_tab = false;
            tab.url = url.clone();
            tab.address = TextEdit::new(url.clone());
            tab.title = host_of(&url);
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
            self.engine.send(EngineCommand::Navigate {
                tab: TabId(id),
                url,
            });
        } else {
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
        }
        self.focus_active();
        self.pane = SidebarPane::None;
    }

    pub fn close_tab(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.engine.send(EngineCommand::CloseTab { tab: TabId(id) });
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.open_tab(None);
            return;
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        self.focus_active();
    }

    pub fn select_tab(&mut self, id: u64) {
        if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
            self.active = index;
            self.focus_active();
        }
    }

    pub fn go(&mut self) {
        let raw = self
            .active_tab()
            .map(|t| t.address.text.clone())
            .unwrap_or_default();
        let search = self.settings.search_engine_url.text.clone();
        let url = normalize_input(&raw, &search);
        self.navigate_active(url);
    }

    pub fn navigate_active(&mut self, url: String) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        if url.is_empty() || url == "about:blank" {
            tab.is_new_tab = true;
            tab.url.clear();
            tab.title = "New tab".into();
            tab.address = TextEdit::new("");
            tab.loading = false;
            tab.progress = 0.0;
            return;
        }
        tab.is_new_tab = false;
        tab.url = url.clone();
        tab.address = TextEdit::new(url.clone());
        tab.blocked_count = 0;
        let id = tab.id;
        self.engine.attach_tab(TabId(id), &self.tabs[self.active].view);
        self.engine.send(EngineCommand::Navigate {
            tab: TabId(id),
            url,
        });
        self.pane = SidebarPane::None;
    }

    pub fn go_back(&mut self) {
        if let Some(tab) = self.active_tab()
            && tab.can_back
        {
            self.engine.send(EngineCommand::Back {
                tab: TabId(tab.id),
            });
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(tab) = self.active_tab()
            && tab.can_forward
        {
            self.engine.send(EngineCommand::Forward {
                tab: TabId(tab.id),
            });
        }
    }

    pub fn reload_or_stop(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let cmd = if tab.loading {
            EngineCommand::Stop {
                tab: TabId(tab.id),
            }
        } else {
            EngineCommand::Reload {
                tab: TabId(tab.id),
            }
        };
        self.engine.send(cmd);
    }

    pub fn toggle_shield(&mut self) {
        self.shield_open = !self.shield_open;
    }

    pub fn set_adblock_enabled(&mut self, enabled: bool) {
        self.settings.adblock_enabled = enabled;
        self.adblocker.set_enabled(enabled);
    }

    pub fn set_cosmetic_enabled(&mut self, enabled: bool) {
        self.settings.block_cosmetic = enabled;
        self.adblocker.set_cosmetic_enabled(enabled);
    }

    pub fn pause_active_host(&mut self, paused: bool) {
        let Some(url) = self.active_tab().map(|t| t.url.clone()) else {
            return;
        };
        let host = host_of(&url);
        if host.is_empty() {
            return;
        }
        self.adblocker.set_paused(&host, paused);
        if paused {
            if !self.settings.paused_hosts.iter().any(|h| h == &host) {
                self.settings.paused_hosts.push(host);
            }
        } else {
            self.settings.paused_hosts.retain(|h| h != &host);
        }
        if let Some(tab) = self.active_tab() {
            self.engine.send(EngineCommand::Reload {
                tab: TabId(tab.id),
            });
        }
    }

    pub fn active_host_paused(&self) -> bool {
        self.active_tab()
            .map(|t| self.adblocker.is_paused(&host_of(&t.url)))
            .unwrap_or(false)
    }

    fn focus_active(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            self.engine.send(EngineCommand::FocusTab {
                tab: TabId(tab.id),
            });
            self.engine.send(EngineCommand::SetVisible {
                tab: TabId(tab.id),
                visible: true,
            });
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            if i != self.active {
                self.engine.send(EngineCommand::SetVisible {
                    tab: TabId(tab.id),
                    visible: false,
                });
            }
        }
    }

    fn sync_engine(&mut self) {
        for tab in &self.tabs {
            self.engine.attach_tab(TabId(tab.id), &tab.view);
        }
        self.engine.poll();
    }

    fn apply_events(&mut self, events: Vec<EngineEvent>) {
        for event in events {
            match event {
                EngineEvent::UrlChanged { tab, url } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.url = url.clone();
                        state.is_new_tab = url.is_empty() || url == "about:blank";
                        state.address = TextEdit::new(url);
                    }
                }
                EngineEvent::TitleChanged { tab, title } => {
                    if let Some(state) = self.tab_mut(tab)
                        && !title.is_empty()
                    {
                        state.title = title;
                    }
                }
                EngineEvent::LoadingChanged { tab, loading } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.loading = loading;
                    }
                }
                EngineEvent::ProgressChanged { tab, progress } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.progress = progress;
                    }
                }
                EngineEvent::HistoryChanged {
                    tab,
                    can_back,
                    can_forward,
                } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.can_back = can_back;
                        state.can_forward = can_forward;
                    }
                }
                EngineEvent::AdBlocked { tab, count, .. } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.blocked_count = count;
                    }
                }
                EngineEvent::NewTabRequested { url } => self.open_tab(Some(url)),
                EngineEvent::FullscreenChanged { tab, active } => {
                    if self.active_tab().map(|t| t.id) == Some(tab.0) {
                        self.fullscreen = active;
                    }
                }
                EngineEvent::Error { message, .. } => {
                    self.engine_error = Some(message);
                }
            }
        }
    }

    fn tab_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|t| t.id == id.0)
    }
}

pub fn normalize_input(raw: &str, search_template: &str) -> String {
    let input = raw.trim();
    if input.is_empty() {
        return "about:blank".into();
    }
    let lower = input.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.starts_with("about:")
    {
        return input.to_string();
    }
    if looks_like_host(input) {
        let scheme = if input.starts_with("localhost") || input.starts_with("127.0.0.1") {
            "http"
        } else {
            "https"
        };
        return format!("{scheme}://{input}");
    }
    let template = if search_template.contains("{}") {
        search_template
    } else {
        DEFAULT_SEARCH
    };
    template.replace("{}", &encode_query(input))
}

fn looks_like_host(input: &str) -> bool {
    if input.contains(' ') {
        return false;
    }
    if input.eq_ignore_ascii_case("localhost") || input.starts_with("localhost:") {
        return true;
    }
    if input.starts_with("127.0.0.1") {
        return true;
    }
    input.contains('.') && !input.starts_with('.') && !input.ends_with('.')
}

fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for b in value.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn setup(s: &mut State, waker: Waker) {
    s.engine.set_waker(waker);
    s.engine.set_adblocker(s.adblocker.clone());
    s.sync_engine();
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    s.sync_engine();
    let pending = s.engine.needs_frame();
    let events = s.engine.drain_events();
    if events.is_empty() {
        return pending;
    }
    s.apply_events(events);
    true
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if s.fullscreen {
            s.fullscreen = false;
            return true;
        }
        if s.shield_open {
            s.shield_open = false;
            return true;
        }
        if s.pane != SidebarPane::None {
            s.pane = SidebarPane::None;
            return true;
        }
        return false;
    }
    if ev.is_command('t') {
        s.open_tab(None);
        return true;
    }
    if ev.is_command('w') {
        if let Some(id) = s.active_tab().map(|t| t.id) {
            s.close_tab(id);
        }
        return true;
    }
    if ev.is_command('l') {
        tx.focus("address-bar", true);
        return true;
    }
    if ev.is_command('r') || ev.key == Key::Function(5) {
        s.reload_or_stop();
        return true;
    }
    if ev.mods.alt && ev.key == Key::Left {
        s.go_back();
        return true;
    }
    if ev.mods.alt && ev.key == Key::Right {
        s.go_forward();
        return true;
    }
    false
}

pub fn desktop_spec() -> AppSpec<State> {
    AppSpec {
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        min_size: Some((800.0, 560.0)),
        ..AppSpec::new(TITLE, (1100.0, 740.0), State::default, view::view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn runtime() -> Runtime<State> {
        Runtime::new(State::default(), view::view, (1100.0, 740.0), Env::new(true, 2.0))
    }

    #[test]
    fn shell_renders_browser_chrome() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("titlebar").is_some());
        assert!(rt.find("tab-strip").is_some());
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("address-bar").is_some());
        assert!(rt.find("shield-button").is_some());
        assert!(rt.find("new-tab-page").is_some());
    }

    #[test]
    fn creating_switching_and_closing_tabs() {
        let mut state = State::default();
        assert_eq!(state.tabs.len(), 1);
        let first = state.tabs[0].id;
        state.open_tab(Some("https://example.com".into()));
        assert_eq!(state.tabs.len(), 2);
        let second = state.tabs[1].id;
        assert_eq!(state.active_tab().map(|t| t.id), Some(second));
        state.select_tab(first);
        assert_eq!(state.active_tab().map(|t| t.id), Some(first));
        state.close_tab(second);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active_tab().map(|t| t.id), Some(first));
    }

    #[test]
    fn new_tab_button_opens_another_tab() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("new-tab").expect("new-tab");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.tabs.len(), 2);
    }

    #[test]
    fn normalize_url_and_search_query() {
        assert_eq!(
            normalize_input("https://example.com/watch", DEFAULT_SEARCH),
            "https://example.com/watch"
        );
        assert_eq!(
            normalize_input("example.com", DEFAULT_SEARCH),
            "https://example.com"
        );
        assert_eq!(
            normalize_input("localhost:3000", DEFAULT_SEARCH),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_input("rust webview", DEFAULT_SEARCH),
            "https://duckduckgo.com/?q=rust+webview"
        );
        assert_eq!(
            normalize_input("file://C:/video.mp4", DEFAULT_SEARCH),
            "file://C:/video.mp4"
        );
    }

    #[test]
    fn shield_popover_and_host_pause() {
        let mut rt = runtime();
        rt.frame(0.0);
        let (x, y) = rt.find("shield-button").expect("shield-button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.shield_open);
        rt.state.navigate_active("https://news.example/story".into());
        rt.state.pause_active_host(true);
        assert!(rt.state.adblocker.is_paused("news.example"));
        rt.state.pause_active_host(false);
        assert!(!rt.state.adblocker.is_paused("news.example"));
    }

    #[test]
    fn fullscreen_hides_browser_chrome() {
        let mut shown = runtime();
        shown.frame(0.0);
        assert!(shown.find("toolbar").is_some());
        let mut state = State::default();
        state.fullscreen = true;
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("toolbar").is_none());
        assert!(rt.find("tab-strip").is_none());
        assert!(rt.find("titlebar").is_none());
    }

    #[test]
    fn address_submit_navigates_mock_engine() {
        let mut state = State::default();
        if let Some(tab) = state.active_tab_mut() {
            tab.address = TextEdit::new("example.com");
        }
        state.go();
        assert_eq!(
            state.active_tab().map(|t| t.url.as_str()),
            Some("https://example.com")
        );
        assert!(!state.active_tab().unwrap().is_new_tab);
    }
}
