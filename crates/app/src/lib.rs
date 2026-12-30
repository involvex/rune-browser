#![forbid(unsafe_code)]

mod profile;
mod ui;
mod view;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use adblock::{AdBlocker, FilterSubscription, RefreshReport, host_of};
use engine::{BrowserEngine, ContextMenuEntry, EngineCommand, EngineEvent, MockEngine, TabId};
use rune::{AppSpec, Key, KeyEvent, NativeView, TextEdit, Tx, Waker};

pub use profile::{
    Bookmark, DownloadEntry, DownloadStatus, FilterRefreshInterval, FontSizeChoice, HistoryEntry,
    NewTabBehavior, SearchEnginePreset, StartupBehavior, StoredExtension, StoredFilterList,
    TrackingPreventionLevel, default_profile_dir,
};
pub use ui::TITLEBAR_H;
pub use view::view;

/// Whether this process can offer Windows default-browser registration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultBrowserStatus {
    /// Headless tests and non-desktop builds.
    #[default]
    Unavailable,
    /// Desktop is running, but HKCU registration is missing.
    NotRegistered,
    /// Listed in Default apps; another browser is still the UserChoice handler.
    Registered,
    /// HTTP or HTTPS UserChoice ProgId is Rune Browser.
    Default,
}

impl DefaultBrowserStatus {
    pub fn summary(self) -> &'static str {
        match self {
            Self::Unavailable => {
                "Default-browser registration is available in the Windows desktop app."
            }
            Self::NotRegistered => {
                "Rune Browser is not registered with Windows yet. Restart the desktop app to register it as a candidate."
            }
            Self::Registered => {
                "Rune Browser is registered. Windows still uses another browser until you pick Rune Browser in Default apps."
            }
            Self::Default => "Rune Browser is the default for HTTP or HTTPS.",
        }
    }
}

pub const TITLE: &str = "Rune Browser";
pub const DEFAULT_HOME: &str = "about:blank";
pub const DEFAULT_SEARCH: &str = "https://duckduckgo.com/?q={}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarPane {
    None,
    Settings,
    History,
    Bookmarks,
    Downloads,
}

/// Whether a shelf action should open the file or reveal its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadOpen {
    File,
    Folder,
}

/// Desktop callback that opens a downloaded file or its folder.
pub type DownloadOpenFn = fn(&Path, DownloadOpen) -> Result<(), String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsSection {
    #[default]
    General,
    Appearance,
    Privacy,
    Data,
    Advanced,
    Extensions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    ClearHistory,
    ClearBookmarks,
    ClearCookies,
    ClearBrowsingData,
    ResetSettings,
    ImportProfile,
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
    skip_history: bool,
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
            skip_history: false,
        }
    }
}

pub struct BrowserSettings {
    pub homepage: TextEdit,
    pub search_engine_url: TextEdit,
    pub adblock_enabled: bool,
    pub paused_hosts: Vec<String>,
    pub block_cosmetic: bool,
    pub theme: profile::ThemeChoice,
    pub startup_behavior: profile::StartupBehavior,
    pub new_tab_behavior: profile::NewTabBehavior,
    pub search_preset: profile::SearchEnginePreset,
    pub default_zoom_percent: u16,
    pub font_size: profile::FontSizeChoice,
    pub https_only: bool,
    pub block_popups: bool,
    pub filter_refresh_interval: profile::FilterRefreshInterval,
    pub downloads_dir: TextEdit,
    pub ask_download_save_as: bool,
    pub tracking_prevention_level: profile::TrackingPreventionLevel,
}

impl BrowserSettings {
    fn new() -> Self {
        Self {
            homepage: TextEdit::new(DEFAULT_HOME),
            search_engine_url: TextEdit::new(DEFAULT_SEARCH),
            adblock_enabled: true,
            paused_hosts: Vec::new(),
            block_cosmetic: true,
            theme: profile::ThemeChoice::System,
            startup_behavior: profile::StartupBehavior::RestoreTabs,
            new_tab_behavior: profile::NewTabBehavior::NewTabPage,
            search_preset: profile::SearchEnginePreset::DuckDuckGo,
            default_zoom_percent: 100,
            font_size: profile::FontSizeChoice::Medium,
            https_only: false,
            block_popups: false,
            filter_refresh_interval: profile::FilterRefreshInterval::Manual,
            downloads_dir: TextEdit::new(""),
            ask_download_save_as: false,
            tracking_prevention_level: profile::TrackingPreventionLevel::Balanced,
        }
    }
}

pub struct State {
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub next_id: u64,
    pub fullscreen: bool,
    pub shield_open: bool,
    pub extensions_open: bool,
    pub pane: SidebarPane,
    pub settings: BrowserSettings,
    pub settings_section: SettingsSection,
    pub settings_search_error: Option<String>,
    pub settings_confirm: Option<SettingsAction>,
    pub settings_export_path: TextEdit,
    pub settings_import_path: TextEdit,
    pub settings_profile_status: Option<String>,
    pub settings_profile_error: Option<String>,
    committed_search: String,
    pub history: Vec<HistoryEntry>,
    pub bookmarks: Vec<Bookmark>,
    pub downloads: Vec<DownloadEntry>,
    next_download_id: u64,
    download_engine_ids: HashMap<u64, u64>,
    download_open: Option<DownloadOpenFn>,
    /// Headless record of open-file / open-folder actions when no desktop opener is attached.
    pub opened_downloads: Vec<(DownloadOpen, String)>,
    pub library_query: TextEdit,
    pub filter_lists: Vec<StoredFilterList>,
    pub filter_list_draft: TextEdit,
    pub filter_list_error: Option<String>,
    pub filter_refreshing: bool,
    pub filter_status: String,
    pub engine_error: Option<String>,
    pub find_open: bool,
    pub find_query: TextEdit,
    pub find_match_count: i32,
    pub find_active_index: i32,
    find_started_query: String,
    pub engine: Box<dyn BrowserEngine>,
    pub adblocker: Arc<AdBlocker>,
    profile_dir: Option<PathBuf>,
    saved_snapshot: Option<String>,
    filter_cache_dir: Option<PathBuf>,
    filter_refresh: Option<Receiver<RefreshReport>>,
    filter_errors: Vec<(String, String)>,
    /// Page-to-host messages drained from the engine (`tab id`, JSON payload).
    pub web_messages: Vec<(u64, String)>,
    pub extensions: Vec<StoredExtension>,
    pub extension_draft: TextEdit,
    pub extension_error: Option<String>,
    pub extension_confirm_install: bool,
    pub extension_export_message: Option<String>,
    injected_urls: Vec<(u64, String)>,
    pending_inject: Vec<(u64, String)>,
    /// Native context-menu entry id -> (extension id, action title) for the active tab.
    context_menu_actions: HashMap<String, (String, String)>,
    pub default_browser_status: DefaultBrowserStatus,
    pub default_browser_error: Option<String>,
    default_browser_open: Option<fn() -> Result<(), String>>,
    default_browser_refresh: Option<fn() -> DefaultBrowserStatus>,
    launch_handoff: Option<Receiver<Option<String>>>,
    launch_watch_start: Option<Box<dyn FnOnce(Waker) + Send>>,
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
            extensions_open: false,
            pane: SidebarPane::None,
            settings: BrowserSettings::new(),
            settings_section: SettingsSection::General,
            settings_search_error: None,
            settings_confirm: None,
            settings_export_path: TextEdit::new(""),
            settings_import_path: TextEdit::new(""),
            settings_profile_status: None,
            settings_profile_error: None,
            committed_search: DEFAULT_SEARCH.into(),
            history: Vec::new(),
            bookmarks: Vec::new(),
            downloads: Vec::new(),
            next_download_id: 1,
            download_engine_ids: HashMap::new(),
            download_open: None,
            opened_downloads: Vec::new(),
            library_query: TextEdit::new(""),
            filter_lists: profile::default_filter_lists(),
            filter_list_draft: TextEdit::new(""),
            filter_list_error: None,
            filter_refreshing: false,
            filter_status: String::new(),
            engine_error,
            find_open: false,
            find_query: TextEdit::new(""),
            find_match_count: 0,
            find_active_index: -1,
            find_started_query: String::new(),
            engine,
            adblocker,
            profile_dir: None,
            saved_snapshot: None,
            filter_cache_dir: None,
            filter_refresh: None,
            filter_errors: Vec::new(),
            web_messages: Vec::new(),
            extensions: Vec::new(),
            extension_draft: TextEdit::new(""),
            extension_error: None,
            extension_confirm_install: false,
            extension_export_message: None,
            injected_urls: Vec::new(),
            pending_inject: Vec::new(),
            context_menu_actions: HashMap::new(),
            default_browser_status: DefaultBrowserStatus::Unavailable,
            default_browser_error: None,
            default_browser_open: None,
            default_browser_refresh: None,
            launch_handoff: None,
            launch_watch_start: None,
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
            let url = upgrade_to_https(&url, self.settings.https_only);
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
        self.persist_if_changed();
    }

    /// Receive URLs handed off by a later desktop process.
    pub fn attach_launch_handoff(&mut self, rx: Receiver<Option<String>>) {
        self.launch_handoff = Some(rx);
    }

    /// Start the desktop handoff watcher once the UI waker exists.
    pub fn attach_launch_watch(&mut self, start: Box<dyn FnOnce(Waker) + Send>) {
        self.launch_watch_start = Some(start);
    }

    /// Open a URL from the process command line after session restore.
    pub fn open_launch_url(&mut self, url: String) {
        let url = url.trim().to_string();
        if url.is_empty() {
            return;
        }
        let replace_blank = self.tabs.len() == 1
            && self
                .active_tab()
                .is_some_and(|tab| tab.is_new_tab && tab.url.is_empty());
        if replace_blank {
            self.navigate_active(url);
        } else {
            self.open_tab(Some(url));
        }
    }

    pub fn attach_default_browser(
        &mut self,
        status: DefaultBrowserStatus,
        open: fn() -> Result<(), String>,
        refresh: fn() -> DefaultBrowserStatus,
    ) {
        self.default_browser_status = status;
        self.default_browser_error = None;
        self.default_browser_open = Some(open);
        self.default_browser_refresh = Some(refresh);
    }

    pub fn refresh_default_browser_status(&mut self) {
        if let Some(refresh) = self.default_browser_refresh {
            self.default_browser_status = refresh();
        }
    }

    pub fn open_default_browser_settings(&mut self) {
        self.refresh_default_browser_status();
        let Some(open) = self.default_browser_open else {
            self.default_browser_error = Some(
                "Default-browser settings are only available in the Windows desktop app.".into(),
            );
            return;
        };
        match open() {
            Ok(()) => self.default_browser_error = None,
            Err(err) => self.default_browser_error = Some(err),
        }
    }

    pub fn open_new_tab(&mut self) {
        match self.settings.new_tab_behavior {
            profile::NewTabBehavior::Homepage => {
                let home = self.settings.homepage.text.trim().to_string();
                if profile::is_recordable_url(&home) {
                    self.open_tab(Some(home));
                    return;
                }
            }
            profile::NewTabBehavior::NewTabPage => {}
        }
        self.open_tab(None);
    }

    pub fn close_tab(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.engine.send(EngineCommand::FindStop { tab: TabId(id) });
        self.engine.send(EngineCommand::CloseTab { tab: TabId(id) });
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.open_tab(None);
            if self.find_open {
                self.find_started_query.clear();
                self.find_from_query();
            }
            return;
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        self.focus_active();
        if self.find_open {
            self.find_started_query.clear();
            self.find_from_query();
        }
        self.persist_if_changed();
    }

    pub fn select_tab(&mut self, id: u64) {
        if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
            if self.find_open {
                self.stop_find_on_active();
            }
            self.active = index;
            self.focus_active();
            if self.find_open {
                self.find_started_query.clear();
                self.find_from_query();
            }
            self.persist_if_changed();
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
        let https_only = self.settings.https_only;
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
            tab.skip_history = false;
            self.persist_if_changed();
            return;
        }
        let url = upgrade_to_https(&url, https_only);
        tab.is_new_tab = false;
        tab.url = url.clone();
        tab.address = TextEdit::new(url.clone());
        tab.blocked_count = 0;
        let id = tab.id;
        self.engine
            .attach_tab(TabId(id), &self.tabs[self.active].view);
        self.engine.send(EngineCommand::Navigate {
            tab: TabId(id),
            url,
        });
        self.pane = SidebarPane::None;
        self.persist_if_changed();
    }

    pub fn go_back(&mut self) {
        if let Some(tab) = self.active_tab()
            && tab.can_back
        {
            self.engine.send(EngineCommand::Back { tab: TabId(tab.id) });
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(tab) = self.active_tab()
            && tab.can_forward
        {
            self.engine
                .send(EngineCommand::Forward { tab: TabId(tab.id) });
        }
    }

    /// Evaluate `script` in the active tab's page context.
    pub fn execute_script(&mut self, script: impl Into<String>) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        self.engine.send(EngineCommand::ExecuteScript {
            tab: TabId(tab.id),
            script: script.into(),
        });
    }

    pub fn reload_or_stop(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let cmd = if tab.loading {
            EngineCommand::Stop { tab: TabId(tab.id) }
        } else {
            EngineCommand::Reload { tab: TabId(tab.id) }
        };
        self.engine.send(cmd);
    }

    /// Open the print dialog for the active tab.
    pub fn print_active(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        self.engine
            .send(EngineCommand::Print { tab: TabId(tab.id) });
    }

    pub fn toggle_shield(&mut self) {
        self.shield_open = !self.shield_open;
        if self.shield_open {
            self.extensions_open = false;
        }
    }

    pub fn toggle_extensions_popup(&mut self) {
        self.extensions_open = !self.extensions_open;
        if self.extensions_open {
            self.shield_open = false;
        }
    }

    pub fn enabled_extension_count(&self) -> usize {
        self.extensions.iter().filter(|item| item.enabled).count()
    }

    pub fn extension_rule_summary(&self, item: &StoredExtension) -> String {
        match extensions::load_from_dir(PathBuf::from(&item.install_path).as_path()) {
            Ok(loaded) => extensions::rules_summary(&loaded.manifest.request_rules),
            Err(_) => "Rules unavailable".into(),
        }
    }

    pub fn extension_rule_count(&self, item: &StoredExtension) -> usize {
        extensions::load_from_dir(PathBuf::from(&item.install_path).as_path())
            .map(|loaded| extensions::rule_count(&loaded.manifest.request_rules))
            .unwrap_or(0)
    }

    /// Actions from `item` whose matches include `url`. Empty when the folder cannot be loaded.
    pub fn extension_actions(
        &self,
        item: &StoredExtension,
        url: &str,
    ) -> Vec<extensions::ContextAction> {
        let Ok(loaded) = extensions::load_from_dir(PathBuf::from(&item.install_path).as_path())
        else {
            return Vec::new();
        };
        loaded
            .manifest
            .actions
            .into_iter()
            .filter(|action| extensions::url_matches_any(url, &action.matches))
            .collect()
    }

    pub fn extension_hash_summary(&self, item: &StoredExtension) -> String {
        item.source_hash
            .clone()
            .unwrap_or_else(|| "Hash unavailable".into())
    }

    /// Where the manifest came from and what a Chrome subset install ignored.
    /// Falls back to re-reading the install folder for legacy profiles that
    /// predate the stored origin/warnings fields.
    pub fn extension_source_summary(&self, item: &StoredExtension) -> String {
        let (origin, warnings) =
            if !item.manifest_origin.trim().is_empty() || !item.load_warnings.is_empty() {
                (item.manifest_origin.trim().to_string(), &item.load_warnings)
            } else {
                match extensions::load_from_dir(PathBuf::from(&item.install_path).as_path()) {
                    Ok(loaded) => {
                        let label = loaded.manifest.origin.label().to_string();
                        let summary = chrome_source_summary(&label, &loaded.warnings);
                        return summary;
                    }
                    Err(_) => ("Rune".to_string(), &item.load_warnings),
                }
            };
        chrome_source_summary(&origin, warnings)
    }

    pub fn extension_action_summary(&self, item: &StoredExtension) -> String {
        match extensions::load_from_dir(PathBuf::from(&item.install_path).as_path()) {
            Ok(loaded) if loaded.manifest.actions.is_empty() => "No actions".into(),
            Ok(loaded) => {
                let titles: Vec<&str> = loaded
                    .manifest
                    .actions
                    .iter()
                    .map(|action| action.title.as_str())
                    .collect();
                format!("{} action(s): {}", titles.len(), titles.join(", "))
            }
            Err(_) => "Actions unavailable".into(),
        }
    }

    /// Run a toolbar action on the active tab. No-op unless the extension is enabled and the tab still matches.
    pub fn run_extension_action(&mut self, id: &str, title: &str) {
        let Some(tab_id) = self.active_tab().map(|tab| tab.id) else {
            return;
        };
        if self.run_extension_action_on_tab(id, title, tab_id) {
            self.extensions_open = false;
        }
    }

    /// Run an action on `tab_id`. Returns false (no scripts sent) unless the
    /// extension is enabled and that tab still matches.
    pub fn run_extension_action_on_tab(&mut self, id: &str, title: &str, tab_id: u64) -> bool {
        let Some(item) = self.extensions.iter().find(|item| item.id == id).cloned() else {
            return false;
        };
        if !item.enabled {
            return false;
        }
        let Some(url) = self
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .map(|tab| tab.url.clone())
        else {
            return false;
        };
        let Some(action) = self
            .extension_actions(&item, &url)
            .into_iter()
            .find(|action| action.title == title)
        else {
            return false;
        };
        let Some(ready) = self.injectable_for(&item) else {
            return false;
        };
        let scripts = extensions::action_scripts_for(&ready, &action);
        for script in scripts {
            self.engine.send(EngineCommand::ExecuteScript {
                tab: TabId(tab_id),
                script,
            });
        }
        true
    }

    /// Refresh the engine's native context-menu entries for the active tab
    /// from enabled extension actions matching its URL.
    fn sync_context_menu_items(&mut self) {
        self.context_menu_actions.clear();
        let Some(tab) = self.active_tab() else {
            return;
        };
        let (tab_id, url) = (tab.id, tab.url.clone());
        let mut items = Vec::new();
        for item in self.extensions.iter().filter(|item| item.enabled) {
            for action in self.extension_actions(item, &url) {
                let entry_id = format!("{}\u{1f}{}", item.id, action.title);
                self.context_menu_actions
                    .insert(entry_id.clone(), (item.id.clone(), action.title.clone()));
                items.push(ContextMenuEntry {
                    id: entry_id,
                    label: action.title,
                });
            }
        }
        self.engine.send(EngineCommand::SetContextMenuItems {
            tab: TabId(tab_id),
            items,
        });
    }

    pub fn set_adblock_enabled(&mut self, enabled: bool) {
        self.settings.adblock_enabled = enabled;
        self.adblocker.set_enabled(enabled);
        self.persist_if_changed();
    }

    pub fn set_cosmetic_enabled(&mut self, enabled: bool) {
        self.settings.block_cosmetic = enabled;
        self.adblocker.set_cosmetic_enabled(enabled);
        self.persist_if_changed();
    }

    pub fn set_theme(&mut self, theme: profile::ThemeChoice) {
        self.settings.theme = theme;
        self.persist_if_changed();
    }

    pub fn set_default_zoom(&mut self, percent: u16) {
        self.settings.default_zoom_percent = profile::clamp_zoom(percent);
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_font_size(&mut self, size: profile::FontSizeChoice) {
        self.settings.font_size = size;
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_https_only(&mut self, enabled: bool) {
        self.settings.https_only = enabled;
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_block_popups(&mut self, enabled: bool) {
        self.settings.block_popups = enabled;
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_filter_refresh_interval(&mut self, interval: profile::FilterRefreshInterval) {
        self.settings.filter_refresh_interval = interval;
        self.persist_if_changed();
    }

    pub fn commit_downloads_dir(&mut self) {
        let dir = self.settings.downloads_dir.text.trim().to_string();
        self.settings.downloads_dir = TextEdit::new(dir);
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_ask_download_save_as(&mut self, enabled: bool) {
        self.settings.ask_download_save_as = enabled;
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn set_tracking_prevention_level(&mut self, level: profile::TrackingPreventionLevel) {
        self.settings.tracking_prevention_level = level;
        self.push_engine_settings();
        self.persist_if_changed();
    }

    fn push_engine_settings(&mut self) {
        let zoom = f64::from(self.settings.default_zoom_percent) / 100.0;
        self.engine.set_zoom_factor(zoom);
        self.engine
            .set_font_size_percent(self.settings.font_size.percent());
        self.engine.set_https_only(self.settings.https_only);
        self.engine.set_block_popups(self.settings.block_popups);
        let dir = self.settings.downloads_dir.text.trim();
        self.engine.set_download_dir(if dir.is_empty() {
            None
        } else {
            Some(PathBuf::from(dir))
        });
        self.engine
            .set_ask_download_save_as(self.settings.ask_download_save_as);
        self.engine
            .set_tracking_prevention_level(self.settings.tracking_prevention_level.to_engine());
    }

    pub fn set_settings_section(&mut self, section: SettingsSection) {
        self.settings_section = section;
        self.settings_confirm = None;
        if section == SettingsSection::General {
            self.refresh_default_browser_status();
        }
    }

    pub fn set_startup_behavior(&mut self, behavior: profile::StartupBehavior) {
        self.settings.startup_behavior = behavior;
        self.persist_if_changed();
    }

    pub fn set_new_tab_behavior(&mut self, behavior: profile::NewTabBehavior) {
        self.settings.new_tab_behavior = behavior;
        self.persist_if_changed();
    }

    pub fn apply_search_preset(&mut self, preset: profile::SearchEnginePreset) {
        self.settings.search_preset = preset;
        self.settings_search_error = None;
        if let Some(template) = preset.template() {
            self.settings.search_engine_url = TextEdit::new(template);
            self.committed_search = template.into();
        }
        self.persist_if_changed();
    }

    pub fn set_custom_search_template(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if !profile::valid_search_template(trimmed) {
            self.settings_search_error =
                Some("Enter an http or https search URL with {} for the query.".into());
            return false;
        }
        self.settings.search_preset = profile::SearchEnginePreset::Custom;
        self.settings.search_engine_url = TextEdit::new(trimmed);
        self.committed_search = trimmed.into();
        self.settings_search_error = None;
        self.persist_if_changed();
        true
    }

    pub fn commit_search_template(&mut self) {
        if self.settings.search_preset != profile::SearchEnginePreset::Custom {
            return;
        }
        let text = self.settings.search_engine_url.text.clone();
        if !self.set_custom_search_template(&text) {
            self.settings.search_engine_url = TextEdit::new(self.committed_search.clone());
        }
    }

    pub fn pause_active_host(&mut self, paused: bool) {
        let Some(url) = self.active_tab().map(|t| t.url.clone()) else {
            return;
        };
        let host = host_of(&url);
        if host.is_empty() {
            return;
        }
        self.set_host_paused(&host, paused);
        if let Some(tab) = self.active_tab() {
            self.engine
                .send(EngineCommand::Reload { tab: TabId(tab.id) });
        }
        self.persist_if_changed();
    }

    pub fn remove_paused_host(&mut self, host: &str) {
        if host.trim().is_empty() {
            return;
        }
        self.set_host_paused(host, false);
        self.persist_if_changed();
    }

    fn set_host_paused(&mut self, host: &str, paused: bool) {
        self.adblocker.set_paused(host, paused);
        if paused {
            if !self.settings.paused_hosts.iter().any(|h| h == host) {
                self.settings.paused_hosts.push(host.to_string());
            }
        } else {
            self.settings.paused_hosts.retain(|h| h != host);
        }
    }

    pub fn toggle_pane(&mut self, pane: SidebarPane) {
        self.pane = if self.pane == pane {
            SidebarPane::None
        } else {
            pane
        };
        if self.pane != SidebarPane::None {
            self.library_query = TextEdit::new("");
            self.settings_confirm = None;
        }
        if self.pane == SidebarPane::Settings {
            self.refresh_default_browser_status();
        }
        self.shield_open = false;
        self.extensions_open = false;
    }

    pub fn open_library_url(&mut self, url: String) {
        self.navigate_active(url);
    }

    pub fn active_bookmarked(&self) -> bool {
        self.active_tab()
            .map(|t| self.is_bookmarked(&t.url))
            .unwrap_or(false)
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    pub fn toggle_bookmark(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if !profile::is_recordable_url(&tab.url) {
            return;
        }
        let url = tab.url.clone();
        let title = if tab.title.is_empty() {
            host_of(&url)
        } else {
            tab.title.clone()
        };
        if self.is_bookmarked(&url) {
            self.remove_bookmark(&url);
            return;
        }
        self.bookmarks.push(Bookmark {
            url,
            title,
            created_at_ms: profile::now_ms(),
        });
        self.persist_if_changed();
    }

    pub fn remove_bookmark(&mut self, url: &str) {
        let before = self.bookmarks.len();
        self.bookmarks.retain(|b| b.url != url);
        if self.bookmarks.len() != before {
            self.persist_if_changed();
        }
    }

    pub fn clear_history(&mut self) {
        if self.history.is_empty() {
            return;
        }
        self.history.clear();
        self.persist_if_changed();
    }

    pub fn clear_bookmarks(&mut self) {
        if self.bookmarks.is_empty() {
            return;
        }
        self.bookmarks.clear();
        self.persist_if_changed();
    }

    pub fn attach_download_open(&mut self, open: DownloadOpenFn) {
        self.download_open = Some(open);
    }

    pub fn clear_downloads(&mut self) {
        if self.downloads.is_empty() {
            return;
        }
        self.downloads.clear();
        self.persist_if_changed();
    }

    pub fn open_download_file(&mut self, id: u64) {
        self.open_download(id, DownloadOpen::File);
    }

    pub fn open_download_folder(&mut self, id: u64) {
        self.open_download(id, DownloadOpen::Folder);
    }

    /// Pause an in-progress download on the shelf.
    pub fn pause_download(&mut self, id: u64) {
        self.control_download(id, DownloadStatus::InProgress, |engine_id| {
            EngineCommand::PauseDownload { id: engine_id }
        });
    }

    /// Resume a paused download on the shelf.
    pub fn resume_download(&mut self, id: u64) {
        self.control_download(id, DownloadStatus::Paused, |engine_id| {
            EngineCommand::ResumeDownload { id: engine_id }
        });
    }

    /// Cancel an in-progress or paused download on the shelf.
    pub fn cancel_download(&mut self, id: u64) {
        let Some(entry) = self.downloads.iter().find(|entry| entry.id == id) else {
            return;
        };
        if entry.status != DownloadStatus::InProgress && entry.status != DownloadStatus::Paused {
            return;
        }
        let Some(engine_id) = self.engine_download_id(id) else {
            return;
        };
        self.engine
            .send(EngineCommand::CancelDownload { id: engine_id });
    }

    fn control_download(
        &mut self,
        id: u64,
        required: DownloadStatus,
        command: impl FnOnce(u64) -> EngineCommand,
    ) {
        let Some(entry) = self.downloads.iter().find(|entry| entry.id == id) else {
            return;
        };
        if entry.status != required {
            return;
        }
        let Some(engine_id) = self.engine_download_id(id) else {
            return;
        };
        self.engine.send(command(engine_id));
    }

    fn engine_download_id(&self, local_id: u64) -> Option<u64> {
        self.download_engine_ids
            .iter()
            .find_map(|(engine_id, mapped)| (*mapped == local_id).then_some(*engine_id))
    }

    fn open_download(&mut self, id: u64, kind: DownloadOpen) {
        let Some(entry) = self.downloads.iter().find(|entry| entry.id == id) else {
            return;
        };
        if kind == DownloadOpen::File && entry.status != DownloadStatus::Completed {
            self.engine_error = Some("That download is not finished yet.".into());
            return;
        }
        if entry.path.is_empty() {
            self.engine_error = Some("That download has no file path yet.".into());
            return;
        }
        let path = PathBuf::from(&entry.path);
        if let Some(open) = self.download_open {
            match open(&path, kind) {
                Ok(()) => self.engine_error = None,
                Err(err) => self.engine_error = Some(err),
            }
            return;
        }
        self.opened_downloads
            .push((kind, path.to_string_lossy().into_owned()));
        self.engine_error = None;
    }

    fn record_download(
        &mut self,
        engine_id: u64,
        url: String,
        path: String,
        status: engine::DownloadStatus,
    ) {
        let status = DownloadStatus::from_engine(status);
        let local_id = if let Some(local) = self.download_engine_ids.get(&engine_id).copied() {
            local
        } else {
            let local = self.next_download_id;
            self.next_download_id = self.next_download_id.saturating_add(1);
            self.download_engine_ids.insert(engine_id, local);
            local
        };
        if let Some(entry) = self.downloads.iter_mut().find(|entry| entry.id == local_id) {
            entry.url = url;
            if !path.is_empty() {
                entry.path = path;
            }
            if entry.status != status {
                entry.status = status;
                entry.finished_at_ms = if download_is_active(status) {
                    0
                } else {
                    profile::now_ms()
                };
            }
        } else {
            self.downloads.push(DownloadEntry {
                id: local_id,
                url,
                path,
                status,
                finished_at_ms: if download_is_active(status) {
                    0
                } else {
                    profile::now_ms()
                },
            });
            if self.downloads.len() > profile::MAX_DOWNLOADS {
                self.downloads.remove(0);
            }
        }
        self.persist_if_changed();
    }

    pub fn clear_cookies(&mut self) {
        self.engine.clear_cookies();
        self.settings_profile_error = None;
        self.settings_profile_status =
            Some("Cookies cleared, including first-party cookies. Sites may sign you out.".into());
    }

    pub fn clear_browsing_data(&mut self) {
        self.engine.clear_browsing_data();
        self.settings_profile_error = None;
        self.settings_profile_status =
            Some("Browsing data cleared, including cookies, cache, and site storage.".into());
    }

    pub fn reset_settings(&mut self) {
        let defaults = profile::StoredSettings::default();
        self.settings.homepage = TextEdit::new(defaults.homepage);
        self.settings.search_engine_url = TextEdit::new(defaults.search_engine_url.clone());
        self.settings.adblock_enabled = defaults.adblock_enabled;
        self.settings.block_cosmetic = defaults.block_cosmetic;
        self.settings.paused_hosts = defaults.paused_hosts;
        self.settings.theme = defaults.theme;
        self.settings.startup_behavior = defaults.startup_behavior;
        self.settings.new_tab_behavior = defaults.new_tab_behavior;
        self.settings.search_preset = defaults.search_preset;
        self.settings.default_zoom_percent = defaults.default_zoom_percent;
        self.settings.font_size = defaults.font_size;
        self.settings.https_only = defaults.https_only;
        self.settings.block_popups = defaults.block_popups;
        self.settings.filter_refresh_interval = defaults.filter_refresh_interval;
        self.settings.downloads_dir = TextEdit::new(defaults.downloads_dir);
        self.settings.ask_download_save_as = defaults.ask_download_save_as;
        self.settings.tracking_prevention_level = defaults.tracking_prevention_level;
        self.committed_search = defaults.search_engine_url;
        self.settings_search_error = None;
        self.settings_confirm = None;
        self.settings_profile_status = None;
        self.settings_profile_error = None;
        self.adblocker.set_enabled(self.settings.adblock_enabled);
        self.adblocker
            .set_cosmetic_enabled(self.settings.block_cosmetic);
        self.adblocker
            .set_paused_hosts(self.settings.paused_hosts.clone());
        self.push_engine_settings();
        self.persist_if_changed();
    }

    pub fn request_settings_action(&mut self, action: SettingsAction) {
        if self.settings_confirm == Some(action) {
            self.confirm_settings_action();
            return;
        }
        self.settings_confirm = Some(action);
    }

    pub fn cancel_settings_action(&mut self) {
        self.settings_confirm = None;
    }

    fn confirm_settings_action(&mut self) {
        let Some(action) = self.settings_confirm.take() else {
            return;
        };
        match action {
            SettingsAction::ClearHistory => self.clear_history(),
            SettingsAction::ClearBookmarks => self.clear_bookmarks(),
            SettingsAction::ClearCookies => self.clear_cookies(),
            SettingsAction::ClearBrowsingData => self.clear_browsing_data(),
            SettingsAction::ResetSettings => self.reset_settings(),
            SettingsAction::ImportProfile => self.import_profile_from_path(),
        }
    }

    pub fn export_profile_to_path(&mut self) {
        self.settings_profile_error = None;
        self.settings_profile_status = None;
        let path = self.settings_export_path.text.trim().to_string();
        if path.is_empty() {
            self.settings_profile_error = Some("Enter a file path to export the profile.".into());
            return;
        }
        let profile = self.snapshot_profile();
        match profile::export_profile_json(&profile) {
            Ok(text) => {
                let path = PathBuf::from(&path);
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                    && let Err(err) = std::fs::create_dir_all(parent)
                {
                    self.settings_profile_error = Some(format!("Could not export profile: {err}"));
                    return;
                }
                match std::fs::write(&path, text) {
                    Ok(()) => {
                        self.settings_profile_status =
                            Some(format!("Exported profile to {}", path.display()));
                    }
                    Err(err) => {
                        self.settings_profile_error =
                            Some(format!("Could not export profile: {err}"));
                    }
                }
            }
            Err(err) => {
                self.settings_profile_error = Some(format!("Could not export profile: {err}"));
            }
        }
    }

    pub fn import_profile_from_path(&mut self) {
        self.settings_profile_error = None;
        self.settings_profile_status = None;
        let path = self.settings_import_path.text.trim().to_string();
        if path.is_empty() {
            self.settings_profile_error = Some("Enter a file path to import a profile.".into());
            return;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                self.settings_profile_error = Some(format!("Could not import profile: {err}"));
                return;
            }
        };
        match profile::import_profile_json(&text) {
            Ok(saved) => {
                self.apply_profile(saved);
                self.rebuild_blocker();
                self.push_engine_settings();
                self.persist_if_changed();
                self.settings_profile_status = Some(
                    "Imported profile. Extension metadata was restored; extension files were not copied."
                        .into(),
                );
            }
            Err(err) => {
                self.settings_profile_error = Some(format!("Could not import profile: {err}"));
            }
        }
    }

    pub fn enable_filter_lists(&mut self, dir: PathBuf) {
        self.filter_cache_dir = Some(dir);
        self.apply_cached_filter_lists();
        self.refresh_filter_lists();
    }

    pub fn filter_cache_ready(&self) -> bool {
        self.filter_cache_dir.is_some()
    }

    pub fn filter_list_updated_ms(&self, id: &str) -> Option<u64> {
        let dir = self.filter_cache_dir.as_ref()?;
        adblock::cache_updated_ms(dir, id)
    }

    pub fn filter_list_error_for(&self, id: &str) -> Option<&str> {
        self.filter_errors
            .iter()
            .find(|(list_id, _)| list_id == id)
            .map(|(_, err)| err.as_str())
    }

    pub fn toggle_filter_list(&mut self, id: &str) {
        let Some(list) = self.filter_lists.iter_mut().find(|item| item.id == id) else {
            return;
        };
        list.enabled = !list.enabled;
        self.rebuild_blocker();
        self.persist_if_changed();
        if self
            .filter_lists
            .iter()
            .any(|item| item.id == id && item.enabled)
        {
            self.refresh_filter_lists();
        }
    }

    pub fn add_filter_list_from_draft(&mut self) {
        let url = self.filter_list_draft.text.trim().to_string();
        if self.add_filter_list(&url) {
            self.filter_list_draft = TextEdit::new("");
        }
    }

    pub fn add_filter_list(&mut self, url: &str) -> bool {
        let url = url.trim();
        self.filter_list_error = None;
        if !adblock::is_http_list_url(url) {
            self.filter_list_error = Some("Enter an http or https list URL.".into());
            return false;
        }
        if self
            .filter_lists
            .iter()
            .any(|item| item.url.eq_ignore_ascii_case(url))
        {
            self.filter_list_error = Some("That list is already subscribed.".into());
            return false;
        }
        if self
            .filter_lists
            .iter()
            .filter(|item| !item.builtin)
            .count()
            >= adblock::MAX_CUSTOM_LISTS
        {
            self.filter_list_error = Some("Custom list limit reached.".into());
            return false;
        }
        let host = host_of(url);
        self.filter_lists.push(StoredFilterList {
            id: adblock::custom_list_id(url),
            title: if host.is_empty() {
                "Custom list".into()
            } else {
                host
            },
            url: url.to_string(),
            enabled: true,
            builtin: false,
        });
        self.rebuild_blocker();
        self.persist_if_changed();
        self.refresh_filter_lists();
        true
    }

    pub fn remove_filter_list(&mut self, id: &str) {
        let before = self.filter_lists.len();
        self.filter_lists
            .retain(|item| item.builtin || item.id != id);
        if self.filter_lists.len() == before {
            return;
        }
        self.filter_errors.retain(|(list_id, _)| list_id != id);
        self.rebuild_blocker();
        self.persist_if_changed();
    }

    pub fn refresh_filter_lists(&mut self) {
        let Some(dir) = self.filter_cache_dir.clone() else {
            return;
        };
        if self.filter_refreshing {
            return;
        }
        let subscriptions = self.subscriptions();
        if !subscriptions.iter().any(|item| item.enabled) {
            self.filter_status = "All filter lists are off. Starter rules still apply.".into();
            self.rebuild_blocker();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.filter_refreshing = true;
        self.filter_status = "Refreshing filter lists…".into();
        self.filter_refresh = Some(rx);
        match thread::Builder::new()
            .name("adblock-refresh".into())
            .spawn(move || {
                let report = adblock::download_subscriptions(&dir, &subscriptions);
                if tx.send(report).is_err() {
                    // The UI dropped the receiver because the browser state was torn down.
                }
            }) {
            Ok(_handle) => {}
            Err(err) => {
                self.filter_refresh = None;
                self.filter_refreshing = false;
                self.filter_status = format!("Could not refresh filter lists: {err}");
            }
        }
    }

    fn subscriptions(&self) -> Vec<FilterSubscription> {
        self.filter_lists
            .iter()
            .map(|item| FilterSubscription {
                id: item.id.clone(),
                title: item.title.clone(),
                url: item.url.clone(),
                enabled: item.enabled,
                builtin: item.builtin,
            })
            .collect()
    }

    fn apply_cached_filter_lists(&mut self) {
        self.rebuild_blocker();
    }

    fn rebuild_blocker(&mut self) {
        let mut lists = Vec::new();
        if let Some(dir) = self.filter_cache_dir.clone() {
            lists.extend(adblock::load_cached_subscriptions(
                &dir,
                &self.subscriptions(),
            ));
        }
        lists.extend(self.extension_filter_sources());
        self.adblocker.replace_lists(lists);
        self.adblocker
            .set_scoped_checker(self.extension_scoped_checker());
    }

    /// Runtime checker for precise `request_rules` patterns (specific scheme,
    /// path, or exact host) from enabled extensions. `None` when none apply.
    fn extension_scoped_checker(&self) -> Option<adblock::ScopedChecker> {
        let mut rules = Vec::new();
        for item in self.extensions.iter().filter(|item| item.enabled) {
            let Ok(loaded) = extensions::load_from_dir(PathBuf::from(&item.install_path).as_path())
            else {
                continue;
            };
            rules.extend(loaded.manifest.request_rules);
        }
        extensions::scoped_checker(&rules)
    }

    fn extension_filter_sources(&self) -> Vec<adblock::FilterSource> {
        let mut sources = Vec::new();
        for item in self.extensions.iter().filter(|item| item.enabled) {
            let Ok(loaded) = extensions::load_from_dir(PathBuf::from(&item.install_path).as_path())
            else {
                continue;
            };
            if let Some(source) = extensions::filter_source_for_manifest(&item.id, &loaded.manifest)
            {
                sources.push(source);
            }
        }
        sources
    }

    fn oldest_enabled_filter_updated_ms(&self) -> Option<u64> {
        let mut oldest: Option<u64> = None;
        let mut any_enabled = false;
        for list in self.filter_lists.iter().filter(|item| item.enabled) {
            any_enabled = true;
            {
                let updated = self.filter_list_updated_ms(&list.id)?;
                oldest = Some(oldest.map_or(updated, |prev| prev.min(updated)));
            }
        }
        if any_enabled { oldest } else { Some(u64::MAX) }
    }

    fn maybe_auto_refresh_filters(&mut self) {
        if self.filter_refreshing || self.filter_cache_dir.is_none() {
            return;
        }
        let hours = self.settings.filter_refresh_interval.hours();
        if filter_refresh_due(
            hours,
            self.oldest_enabled_filter_updated_ms(),
            profile::now_ms(),
        ) {
            self.refresh_filter_lists();
        }
    }

    fn poll_launch_handoff(&mut self) -> bool {
        let mut incoming = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = self.launch_handoff.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(item) => incoming.push(item),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        } else {
            return false;
        }
        if disconnected {
            self.launch_handoff = None;
        }
        let mut opened = false;
        for item in incoming {
            match item {
                Some(url) => {
                    if let Some(normalized) = launch_url_from_arg(&url) {
                        self.open_launch_url(normalized);
                        opened = true;
                    }
                }
                None => {
                    opened = true;
                }
            }
        }
        opened
    }

    fn poll_filter_refresh(&mut self) -> bool {
        let Some(rx) = self.filter_refresh.as_ref() else {
            return self.filter_refreshing;
        };
        match rx.try_recv() {
            Ok(report) => {
                self.filter_refresh = None;
                self.filter_refreshing = false;
                self.filter_errors = report.errors;
                self.rebuild_blocker();
                let failed = self.filter_errors.len();
                self.filter_status = if failed == 0 {
                    "Filter lists updated.".into()
                } else {
                    format!("{failed} list(s) failed to refresh.")
                };
                true
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.filter_refresh = None;
                self.filter_refreshing = false;
                self.filter_status = "Filter list refresh stopped.".into();
                true
            }
        }
    }

    pub fn enable_persistence(&mut self, dir: PathBuf) {
        self.profile_dir = Some(dir);
        if let Some(dir) = self.profile_dir.clone()
            && let Some(saved) = profile::load_profile(&dir)
        {
            self.apply_profile(saved);
        }
        self.persist_if_changed();
    }

    fn apply_profile(&mut self, saved: profile::Profile) {
        self.settings.homepage = TextEdit::new(saved.settings.homepage);
        let search = if profile::valid_search_template(&saved.settings.search_engine_url) {
            saved.settings.search_engine_url
        } else {
            DEFAULT_SEARCH.into()
        };
        self.settings.search_engine_url = TextEdit::new(search.clone());
        self.committed_search = search.clone();
        self.settings.adblock_enabled = saved.settings.adblock_enabled;
        self.settings.block_cosmetic = saved.settings.block_cosmetic;
        self.settings.paused_hosts = saved.settings.paused_hosts;
        self.settings.theme = saved.settings.theme;
        self.settings.startup_behavior = saved.settings.startup_behavior;
        self.settings.new_tab_behavior = saved.settings.new_tab_behavior;
        self.settings.search_preset =
            if saved.settings.search_preset == profile::SearchEnginePreset::Custom {
                profile::SearchEnginePreset::Custom
            } else {
                profile::SearchEnginePreset::from_template(&search)
            };
        self.settings.default_zoom_percent =
            profile::clamp_zoom(saved.settings.default_zoom_percent);
        self.settings.font_size = saved.settings.font_size;
        self.settings.https_only = saved.settings.https_only;
        self.settings.block_popups = saved.settings.block_popups;
        self.settings.filter_refresh_interval = saved.settings.filter_refresh_interval;
        self.settings.downloads_dir = TextEdit::new(saved.settings.downloads_dir);
        self.settings.ask_download_save_as = saved.settings.ask_download_save_as;
        self.settings.tracking_prevention_level = saved.settings.tracking_prevention_level;
        self.settings_search_error = None;
        self.push_engine_settings();
        self.adblocker.set_enabled(self.settings.adblock_enabled);
        self.adblocker
            .set_cosmetic_enabled(self.settings.block_cosmetic);
        self.adblocker
            .set_paused_hosts(self.settings.paused_hosts.clone());
        self.history = saved.history;
        self.bookmarks = saved.bookmarks;
        self.downloads = profile::normalize_downloads(saved.downloads);
        self.next_download_id = self
            .downloads
            .iter()
            .map(|entry| entry.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.download_engine_ids.clear();
        self.filter_lists = profile::normalize_filter_lists(saved.filter_lists);
        self.extensions = saved.extensions;
        match self.settings.startup_behavior {
            profile::StartupBehavior::RestoreTabs => self.restore_session(saved.session),
            profile::StartupBehavior::Homepage => self.open_startup_homepage(),
        }
        self.apply_cached_filter_lists();
    }

    fn open_startup_homepage(&mut self) {
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            self.engine.send(EngineCommand::CloseTab { tab: TabId(id) });
        }
        self.tabs.clear();
        self.active = 0;
        let home = self.settings.homepage.text.trim().to_string();
        if profile::is_recordable_url(&home) {
            self.open_tab(Some(home));
        } else {
            self.open_tab(None);
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.skip_history = true;
        }
        self.pane = SidebarPane::None;
        self.sync_engine();
        let events = self.engine.drain_events();
        if !events.is_empty() {
            self.apply_events(events);
        }
    }

    fn restore_session(&mut self, session: profile::StoredSession) {
        if session.tabs.is_empty() {
            return;
        }
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            self.engine.send(EngineCommand::CloseTab { tab: TabId(id) });
        }
        self.tabs.clear();
        self.active = 0;
        for stored in session.tabs {
            if profile::is_recordable_url(&stored.url) {
                self.open_tab(Some(stored.url.clone()));
                if let Some(tab) = self.active_tab_mut() {
                    if !stored.title.is_empty() {
                        tab.title = stored.title;
                    }
                    tab.skip_history = true;
                }
            } else {
                self.open_tab(None);
                if let Some(tab) = self.active_tab_mut() {
                    tab.skip_history = true;
                }
            }
        }
        if session.active < self.tabs.len() {
            self.active = session.active;
            self.focus_active();
        }
        self.pane = SidebarPane::None;
        self.sync_engine();
        let events = self.engine.drain_events();
        if !events.is_empty() {
            self.apply_events(events);
        }
    }

    fn snapshot_profile(&self) -> profile::Profile {
        profile::Profile {
            settings: profile::StoredSettings {
                homepage: self.settings.homepage.text.clone(),
                search_engine_url: if profile::valid_search_template(
                    &self.settings.search_engine_url.text,
                ) {
                    self.settings.search_engine_url.text.clone()
                } else {
                    self.committed_search.clone()
                },
                adblock_enabled: self.settings.adblock_enabled,
                paused_hosts: self.settings.paused_hosts.clone(),
                block_cosmetic: self.settings.block_cosmetic,
                theme: self.settings.theme,
                startup_behavior: self.settings.startup_behavior,
                new_tab_behavior: self.settings.new_tab_behavior,
                search_preset: self.settings.search_preset,
                default_zoom_percent: profile::clamp_zoom(self.settings.default_zoom_percent),
                font_size: self.settings.font_size,
                https_only: self.settings.https_only,
                block_popups: self.settings.block_popups,
                filter_refresh_interval: self.settings.filter_refresh_interval,
                downloads_dir: self.settings.downloads_dir.text.trim().to_string(),
                ask_download_save_as: self.settings.ask_download_save_as,
                tracking_prevention_level: self.settings.tracking_prevention_level,
            },
            session: profile::StoredSession {
                active: self.active,
                tabs: self
                    .tabs
                    .iter()
                    .map(|tab| profile::StoredTab {
                        url: if tab.is_new_tab {
                            String::new()
                        } else {
                            tab.url.clone()
                        },
                        title: tab.title.clone(),
                    })
                    .collect(),
            },
            history: self.history.clone(),
            bookmarks: self.bookmarks.clone(),
            downloads: self.downloads.clone(),
            filter_lists: self.filter_lists.clone(),
            extensions: self.extensions.clone(),
        }
    }

    fn persist_if_changed(&mut self) {
        let Some(dir) = self.profile_dir.clone() else {
            return;
        };
        let profile = self.snapshot_profile();
        if profile::valid_search_template(&profile.settings.search_engine_url) {
            self.committed_search = profile.settings.search_engine_url.clone();
        }
        let Ok(text) = serde_json::to_string(&profile) else {
            return;
        };
        if self.saved_snapshot.as_deref() == Some(text.as_str()) {
            return;
        }
        if profile::save_profile(&dir, &profile).is_ok() {
            self.saved_snapshot = Some(text);
        }
    }

    fn record_visit(&mut self, url: &str, title: &str) {
        if !profile::is_recordable_url(url) {
            return;
        }
        let title = if title.is_empty() {
            host_of(url)
        } else {
            title.to_string()
        };
        if let Some(last) = self.history.last_mut()
            && last.url == url
        {
            last.title = title;
            last.visited_at_ms = profile::now_ms();
            return;
        }
        self.history.push(HistoryEntry {
            url: url.to_string(),
            title,
            visited_at_ms: profile::now_ms(),
        });
        if self.history.len() > profile::MAX_HISTORY {
            let extra = self.history.len() - profile::MAX_HISTORY;
            self.history.drain(0..extra);
        }
    }

    fn update_visit_title(&mut self, url: &str, title: &str) {
        if title.is_empty() {
            return;
        }
        if let Some(entry) = self.history.iter_mut().rev().find(|e| e.url == url) {
            entry.title = title.to_string();
        }
        if let Some(bookmark) = self.bookmarks.iter_mut().find(|b| b.url == url) {
            bookmark.title = title.to_string();
        }
    }

    pub fn active_host_paused(&self) -> bool {
        self.active_tab()
            .map(|t| self.adblocker.is_paused(&host_of(&t.url)))
            .unwrap_or(false)
    }

    fn focus_active(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            self.engine
                .send(EngineCommand::FocusTab { tab: TabId(tab.id) });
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
        self.sync_context_menu_items();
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
                    let mut record = false;
                    let mut title = String::new();
                    if let Some(state) = self.tab_mut(tab) {
                        let skip = state.skip_history;
                        state.skip_history = false;
                        state.url = url.clone();
                        state.is_new_tab = url.is_empty() || url == "about:blank";
                        state.address = TextEdit::new(url.clone());
                        title = state.title.clone();
                        record = !skip;
                    }
                    if record {
                        self.record_visit(&url, &title);
                    }
                    self.queue_extension_inject(tab, &url);
                    if self.active_tab().map(|item| item.id) == Some(tab.0) {
                        self.sync_context_menu_items();
                    }
                }
                EngineEvent::TitleChanged { tab, title } => {
                    let url = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab.0)
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    if let Some(state) = self.tab_mut(tab)
                        && !title.is_empty()
                    {
                        state.title = title.clone();
                    }
                    self.update_visit_title(&url, &title);
                }
                EngineEvent::LoadingChanged { tab, loading } => {
                    if let Some(state) = self.tab_mut(tab) {
                        state.loading = loading;
                    }
                    if loading {
                        self.injected_urls.retain(|(id, _)| *id != tab.0);
                    } else {
                        self.flush_pending_inject(tab);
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
                EngineEvent::WebMessage { tab, json } => {
                    self.handle_extension_message(&json);
                    self.web_messages.push((tab.0, json));
                }
                EngineEvent::ContextMenuItemSelected { tab, id } => {
                    if let Some((ext_id, title)) = self.context_menu_actions.get(&id).cloned() {
                        self.run_extension_action_on_tab(&ext_id, &title, tab.0);
                    }
                }
                EngineEvent::FindResult {
                    tab,
                    match_count,
                    active_index,
                } => {
                    if self.active_tab().map(|item| item.id) == Some(tab.0) {
                        self.find_match_count = match_count;
                        self.find_active_index = active_index;
                    }
                }
                EngineEvent::DownloadUpdated {
                    id,
                    url,
                    path,
                    status,
                    ..
                } => {
                    self.record_download(id, url, path, status);
                }
            }
        }
    }

    fn tab_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        self.tabs.iter_mut().find(|t| t.id == id.0)
    }

    pub fn toggle_find(&mut self) {
        if self.find_open {
            self.close_find();
        } else {
            self.open_find();
        }
    }

    pub fn open_find(&mut self) {
        self.find_open = true;
        self.shield_open = false;
        self.extensions_open = false;
        if !self.find_query.text.trim().is_empty() {
            self.find_from_query();
        }
    }

    pub fn close_find(&mut self) {
        self.stop_find_on_active();
        self.find_open = false;
        self.find_match_count = 0;
        self.find_active_index = -1;
        self.find_started_query.clear();
    }

    /// Start find when the query changed, otherwise move to the next match.
    pub fn find_from_query(&mut self) {
        if !self.find_open {
            return;
        }
        let query = self.find_query.text.trim().to_string();
        if query.is_empty() {
            self.stop_find_on_active();
            self.find_match_count = 0;
            self.find_active_index = -1;
            self.find_started_query.clear();
            return;
        }
        if query == self.find_started_query {
            self.find_next();
            return;
        }
        let Some(tab_id) = self.active_tab().map(|tab| tab.id) else {
            return;
        };
        self.find_started_query = query.clone();
        self.engine.send(EngineCommand::FindStart {
            tab: TabId(tab_id),
            query,
        });
    }

    pub fn find_next(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if self.find_started_query.is_empty() {
            self.find_from_query();
            return;
        }
        self.engine
            .send(EngineCommand::FindNext { tab: TabId(tab.id) });
    }

    pub fn find_previous(&mut self) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if self.find_started_query.is_empty() {
            self.find_from_query();
            return;
        }
        self.engine
            .send(EngineCommand::FindPrevious { tab: TabId(tab.id) });
    }

    fn stop_find_on_active(&mut self) {
        if let Some(tab) = self.active_tab() {
            self.engine
                .send(EngineCommand::FindStop { tab: TabId(tab.id) });
        }
    }

    fn poll_find_query(&mut self) -> bool {
        if !self.find_open {
            return false;
        }
        let query = self.find_query.text.trim().to_string();
        if query == self.find_started_query {
            return false;
        }
        if query.is_empty() {
            self.stop_find_on_active();
            self.find_match_count = 0;
            self.find_active_index = -1;
            self.find_started_query.clear();
            return true;
        }
        let Some(tab_id) = self.active_tab().map(|tab| tab.id) else {
            return false;
        };
        self.find_started_query = query.clone();
        self.engine.send(EngineCommand::FindStart {
            tab: TabId(tab_id),
            query,
        });
        true
    }

    pub fn install_extension_from_draft(&mut self) {
        let path = self.extension_draft.text.trim().to_string();
        if !self.extension_confirm_install {
            self.extension_error = None;
            if path.is_empty() {
                self.extension_error =
                    Some("Enter a local extension folder or .rune-ext.zip.".into());
                return;
            }
            if !extensions::is_local_install_path(&path) {
                self.extension_error =
                    Some("Install from a local folder. Remote URLs are not allowed.".into());
                return;
            }
            self.extension_confirm_install = true;
            return;
        }
        if self.install_extension_from_path(&path) {
            self.extension_draft = TextEdit::new("");
            self.extension_confirm_install = false;
        }
    }

    pub fn cancel_extension_install(&mut self) {
        self.extension_confirm_install = false;
    }

    pub fn install_extension_from_path(&mut self, path: &str) -> bool {
        self.extension_error = None;
        let path = path.trim();
        if !extensions::is_local_install_path(path) {
            self.extension_error =
                Some("Install from a local folder. Remote URLs are not allowed.".into());
            return false;
        }
        let src = PathBuf::from(path);
        let zip_install = is_extension_zip(&src);
        let mut staging = None;
        let loaded = if zip_install {
            let dest = std::env::temp_dir().join(format!(
                "rune-ext-import-{}-{}",
                std::process::id(),
                profile::now_ms()
            ));
            match extensions::import_extension_zip(&src, &dest) {
                Ok((loaded, _)) => {
                    staging = Some(dest);
                    loaded
                }
                Err(err) => {
                    self.extension_error = Some(err);
                    return false;
                }
            }
        } else {
            match extensions::load_from_dir(&src) {
                Ok(loaded) => loaded,
                Err(err) => {
                    self.extension_error = Some(err);
                    return false;
                }
            }
        };
        let install_src = staging.clone().unwrap_or_else(|| src.clone());
        let id = extensions::extension_id(&loaded.manifest.name, path);
        if self.extensions.iter().any(|item| item.id == id) {
            if let Some(dir) = staging
                && let Err(_err) = std::fs::remove_dir_all(dir)
            {
                // Staging leftover does not change the already-installed rejection.
            }
            self.extension_error = Some("That extension is already installed.".into());
            return false;
        }
        let install_path = if let Some(profile_dir) = self.profile_dir.clone() {
            let dest = extensions::profile_extension_dir(&profile_dir, &id);
            match extensions::copy_extension_dir(&install_src, &dest) {
                Ok(_) => {
                    if let Some(dir) = staging
                        && let Err(_err) = std::fs::remove_dir_all(dir)
                    {
                        // The copied profile dir is the install source of truth.
                    }
                    dest.to_string_lossy().into_owned()
                }
                Err(err) => {
                    if let Some(dir) = staging
                        && let Err(_err) = std::fs::remove_dir_all(dir)
                    {
                        // Copy already failed; leftover staging is cleaned on the next import.
                    }
                    self.extension_error = Some(err);
                    return false;
                }
            }
        } else {
            install_src.to_string_lossy().into_owned()
        };
        let source_hash = extensions::load_from_dir(Path::new(&install_path))
            .ok()
            .and_then(|copied| {
                extensions::extension_content_hash(Path::new(&install_path), &copied.manifest).ok()
            });
        self.extensions.push(StoredExtension {
            id,
            name: loaded.manifest.name,
            version: loaded.manifest.version,
            enabled: false,
            install_path,
            permissions: loaded.manifest.permissions,
            source_hash,
            manifest_origin: loaded.manifest.origin.label().to_string(),
            load_warnings: loaded.warnings.clone(),
        });
        self.rebuild_blocker();
        self.persist_if_changed();
        self.sync_context_menu_items();
        true
    }

    pub fn toggle_extension(&mut self, id: &str) {
        let Some(item) = self.extensions.iter_mut().find(|item| item.id == id) else {
            return;
        };
        item.enabled = !item.enabled;
        self.rebuild_blocker();
        self.persist_if_changed();
        self.sync_context_menu_items();
    }

    pub fn remove_extension(&mut self, id: &str) {
        let before = self.extensions.len();
        self.extensions.retain(|item| item.id != id);
        if self.extensions.len() == before {
            return;
        }
        if let Some(dir) = self.profile_dir.clone()
            && let Err(err) = std::fs::remove_dir_all(extensions::profile_extension_dir(&dir, id))
        {
            self.extension_error = Some(err.to_string());
        }
        self.rebuild_blocker();
        self.persist_if_changed();
        self.sync_context_menu_items();
    }

    pub fn export_extension(&mut self, id: &str) -> bool {
        self.extension_error = None;
        self.extension_export_message = None;
        let Some(item) = self.extensions.iter().find(|item| item.id == id).cloned() else {
            self.extension_error = Some("That extension is not installed.".into());
            return false;
        };
        let Some(profile_dir) = self.profile_dir.clone() else {
            self.extension_error = Some("Export needs a saved profile directory.".into());
            return false;
        };
        let export_dir = profile_dir.join("extensions-export");
        let version = sanitize_export_token(&item.version);
        let export_path = export_dir.join(format!("{}-{version}.rune-ext.zip", item.id));
        match extensions::package_extension_dir(Path::new(&item.install_path), &export_path) {
            Ok(hash) => {
                self.extension_export_message = Some(format!(
                    "Exported {} ({hash})",
                    export_path.to_string_lossy()
                ));
                true
            }
            Err(err) => {
                self.extension_error = Some(err);
                false
            }
        }
    }

    pub fn reset_extension_storage(&mut self, id: &str) {
        let Some(dir) = self.profile_dir.clone() else {
            return;
        };
        if let Err(err) = extensions::reset_storage(&dir, id) {
            self.extension_error = Some(err);
        }
    }

    fn queue_extension_inject(&mut self, tab: TabId, url: &str) {
        if url.is_empty() || url == "about:blank" {
            return;
        }
        let loading = self
            .tabs
            .iter()
            .find(|item| item.id == tab.0)
            .map(|item| item.loading)
            .unwrap_or(false);
        if loading {
            self.pending_inject.retain(|(id, _)| *id != tab.0);
            self.pending_inject.push((tab.0, url.to_string()));
            return;
        }
        self.inject_extensions(tab, url);
    }

    fn flush_pending_inject(&mut self, tab: TabId) {
        let url = self
            .pending_inject
            .iter()
            .find(|(id, _)| *id == tab.0)
            .map(|(_, url)| url.clone())
            .or_else(|| {
                self.tabs
                    .iter()
                    .find(|item| item.id == tab.0)
                    .map(|item| item.url.clone())
            })
            .unwrap_or_default();
        self.pending_inject.retain(|(id, _)| *id != tab.0);
        if !url.is_empty() {
            self.inject_extensions(tab, &url);
        }
    }

    fn inject_extensions(&mut self, tab: TabId, url: &str) {
        if self
            .injected_urls
            .iter()
            .any(|(id, seen)| *id == tab.0 && seen == url)
        {
            return;
        }
        let scripts = self.extension_scripts_for(url);
        if scripts.is_empty() {
            return;
        }
        self.injected_urls.retain(|(id, _)| *id != tab.0);
        self.injected_urls.push((tab.0, url.to_string()));
        for script in scripts {
            self.engine
                .send(EngineCommand::ExecuteScript { tab, script });
        }
    }

    fn extension_scripts_for(&self, url: &str) -> Vec<String> {
        let mut ready = Vec::new();
        for item in self.extensions.iter().filter(|item| item.enabled) {
            if let Some(injectable) = self.injectable_for(item) {
                ready.push(injectable);
            }
        }
        extensions::scripts_for_url(url, &ready)
    }

    fn injectable_for(&self, item: &StoredExtension) -> Option<extensions::InjectableExtension> {
        let loaded = extensions::load_from_dir(PathBuf::from(&item.install_path).as_path()).ok()?;
        let allow_storage = item.enabled
            && item
                .permissions
                .iter()
                .any(|perm| perm.eq_ignore_ascii_case("storage"));
        let storage = if allow_storage {
            self.profile_dir
                .as_ref()
                .map(|dir| extensions::load_storage(dir, &item.id))
                .unwrap_or_else(|| "{}".into())
        } else {
            "{}".into()
        };
        Some(extensions::injectable_from_loaded(
            item.id.clone(),
            loaded,
            storage,
            allow_storage,
        ))
    }

    fn handle_extension_message(&mut self, json: &str) {
        let Some(extensions::BridgeCall::StorageSet { id, data }) =
            extensions::parse_bridge_message(json)
        else {
            return;
        };
        let Some(item) = self.extensions.iter().find(|item| item.id == id) else {
            return;
        };
        if !item.enabled
            || !item
                .permissions
                .iter()
                .any(|perm| perm.eq_ignore_ascii_case("storage"))
        {
            return;
        }
        let Some(dir) = self.profile_dir.clone() else {
            return;
        };
        if let Err(err) = extensions::save_storage(&dir, &id, &data.to_string()) {
            self.extension_error = Some(format!("Could not save storage for {id}: {err}"));
        }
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

/// First command-line argument that is an HTTP(S)/file URL or a local HTML path.
pub fn launch_url_from_args<I, S>(args: I) -> Option<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    for arg in args {
        if let Some(url) = launch_url_from_arg(arg.as_ref()) {
            return Some(url);
        }
    }
    None
}

fn launch_url_from_arg(raw: &str) -> Option<String> {
    let arg = raw.trim().trim_matches('"');
    if arg.is_empty() || arg.starts_with('-') {
        return None;
    }
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
    {
        return Some(arg.to_string());
    }
    let path = Path::new(arg);
    if looks_like_html_path(path) || path.is_file() {
        return file_url_from_path(path);
    }
    None
}

fn looks_like_html_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "htm" | "html" | "shtml" | "xhtml" | "xht"
            )
        })
}

fn file_url_from_path(path: &Path) -> Option<String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut normalized = absolute.to_string_lossy().replace('\\', "/");
    if !normalized.starts_with('/') {
        normalized.insert(0, '/');
    }
    Some(format!("file://{}", encode_file_url_path(&normalized)))
}

fn encode_file_url_path(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Upgrade `http://` to `https://` when HTTPS-only is on, except local hosts.
pub fn upgrade_to_https(url: &str, enabled: bool) -> String {
    if !enabled {
        return url.to_string();
    }
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") {
        return url.to_string();
    }
    if let Some(host) = engine::url_host(trimmed)
        && engine::is_local_host(&host)
    {
        return url.to_string();
    }
    format!("https://{}", &trimmed[7..])
}

/// Whether enabled filter lists should refresh. Manual (`None`) is never due.
pub fn filter_refresh_due(
    interval_hours: Option<u64>,
    oldest_updated_ms: Option<u64>,
    now_ms: u64,
) -> bool {
    let Some(hours) = interval_hours else {
        return false;
    };
    let Some(updated) = oldest_updated_ms else {
        return true;
    };
    now_ms.saturating_sub(updated) >= hours.saturating_mul(3_600_000)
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
    s.engine.set_waker(waker.clone());
    if let Some(start) = s.launch_watch_start.take() {
        start(waker);
    }
    s.engine.set_adblocker(s.adblocker.clone());
    s.push_engine_settings();
    s.sync_engine();
}

fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    s.sync_engine();
    let pending = s.engine.needs_frame();
    let events = s.engine.drain_events();
    let had_events = !events.is_empty();
    if had_events {
        s.apply_events(events);
    }
    let lists_updated = s.poll_filter_refresh();
    let handed_off = s.poll_launch_handoff();
    let find_updated = s.poll_find_query();
    s.maybe_auto_refresh_filters();
    s.persist_if_changed();
    pending || had_events || lists_updated || handed_off || find_updated
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if s.find_open {
            s.close_find();
            return true;
        }
        if s.fullscreen {
            s.fullscreen = false;
            return true;
        }
        if s.shield_open {
            s.shield_open = false;
            return true;
        }
        if s.extensions_open {
            s.extensions_open = false;
            return true;
        }
        if s.pane != SidebarPane::None {
            s.pane = SidebarPane::None;
            return true;
        }
        return false;
    }
    if ev.is_command('t') {
        s.open_new_tab();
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
    if ev.is_command('f') {
        s.open_find();
        tx.focus("find-bar", true);
        return true;
    }
    if s.find_open && ev.key == Key::Function(3) {
        if ev.mods.shift {
            s.find_previous();
        } else {
            s.find_next();
        }
        return true;
    }
    if ev.is_command('r') || ev.key == Key::Function(5) {
        s.reload_or_stop();
        return true;
    }
    if ev.is_command('p') {
        s.print_active();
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
    if ev.is_command('d') {
        s.toggle_bookmark();
        return true;
    }
    if ev.is_command('h') {
        s.toggle_pane(SidebarPane::History);
        return true;
    }
    if ev.is_command('b') && ev.mods.shift {
        s.toggle_pane(SidebarPane::Bookmarks);
        return true;
    }
    if ev.is_command('j') {
        s.toggle_pane(SidebarPane::Downloads);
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

/// `Rune extension`, or `Chrome MV3 (content scripts only)` plus any
/// unsupported parts that were ignored at load time.
fn chrome_source_summary(origin: &str, warnings: &[String]) -> String {
    let label = if origin.is_empty() { "Rune" } else { origin };
    let mut summary = if label == "Rune" {
        "Rune extension".to_string()
    } else {
        format!("{label} (content scripts only)")
    };
    if !warnings.is_empty() {
        summary.push_str(&format!(" · {}", warnings.join("; ")));
    }
    summary
}

fn is_extension_zip(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

fn download_is_active(status: DownloadStatus) -> bool {
    matches!(status, DownloadStatus::InProgress | DownloadStatus::Paused)
}

fn sanitize_export_token(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "export".into()
    } else {
        cleaned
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
    use rune::{Env, Runtime};

    fn runtime() -> Runtime<State> {
        Runtime::new(
            State::default(),
            view::view,
            (1100.0, 740.0),
            Env::new(true, 2.0),
        )
    }

    #[test]
    fn shell_renders_browser_chrome() {
        let mut rt = runtime();
        rt.frame(0.0);
        assert!(rt.find("titlebar").is_some());
        assert!(rt.find("brand-mark").is_some());
        assert!(rt.find("tab-strip").is_some());
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("address-bar").is_some());
        assert!(rt.find("shield-button").is_some());
        assert!(rt.find("extensions-button").is_some());
        assert!(rt.find("bookmark-button").is_some());
        assert!(rt.find("history-button").is_some());
        assert!(rt.find("bookmarks-button").is_some());
        assert!(rt.find("downloads-button").is_some());
        assert!(rt.find("find-button").is_some());
        assert!(rt.find("new-tab-page").is_some());
        assert!(rt.find("find-bar").is_none());
    }

    #[test]
    fn find_bar_searches_the_active_page() {
        let mut state = State::default();
        state.open_tab(Some("https://example.com/watch".into()));
        drain(&mut state);
        state.open_find();
        state.find_query = TextEdit::new("example");
        assert!(state.poll_find_query());
        drain(&mut state);
        assert!(state.find_open);
        assert!(state.find_match_count >= 1);
        assert_eq!(state.find_active_index, 1);
        let first = state.find_active_index;
        state.find_next();
        drain(&mut state);
        if state.find_match_count > 1 {
            assert_ne!(state.find_active_index, first);
        }
        state.close_find();
        drain(&mut state);
        assert!(!state.find_open);
        assert_eq!(state.find_match_count, 0);
        assert_eq!(state.find_active_index, -1);

        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("find-bar").is_none());
        let (x, y) = rt.find("find-button").expect("find-button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.find_open);
        assert!(rt.find("find-bar").is_some());
        assert!(rt.find("find-bar-row").is_some());
        assert!(rt.find("find-close").is_some());
        let (x, y) = rt.find("find-close").expect("find-close");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(2.0 / 60.0);
        assert!(!rt.state.find_open);
        assert!(rt.find("find-bar").is_none());
    }

    #[test]
    fn print_opens_for_the_active_tab() {
        let mut state = State::default();
        state.open_tab(Some("https://example.com/watch".into()));
        drain(&mut state);
        assert_eq!(state.engine.prints_requested(), 0);
        state.print_active();
        drain(&mut state);
        assert_eq!(state.engine.prints_requested(), 1);

        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.state.print_active();
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.engine.prints_requested(), 2);
        assert!(rt.state.engine_error.is_none());
    }

    #[test]
    fn downloads_shelf_lists_and_opens_recent_files() {
        let mut state = State::default();
        state.apply_events(vec![engine::EngineEvent::DownloadUpdated {
            id: 1,
            tab: engine::TabId(1),
            url: "https://example.com/report.pdf".into(),
            path: r"C:\Downloads\report.pdf".into(),
            status: engine::DownloadStatus::Completed,
        }]);
        assert_eq!(state.downloads.len(), 1);
        assert_eq!(state.downloads[0].path, r"C:\Downloads\report.pdf");
        assert_eq!(state.downloads[0].status, DownloadStatus::Completed);

        state.pane = SidebarPane::Downloads;
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("downloads-pane").is_some());
        assert!(rt.find("download-row-1").is_some());
        assert!(rt.find("download-open-1").is_some());
        assert!(rt.find("download-folder-1").is_some());

        rt.state.open_download_file(1);
        rt.state.open_download_folder(1);
        assert_eq!(
            rt.state.opened_downloads,
            vec![
                (DownloadOpen::File, r"C:\Downloads\report.pdf".into()),
                (DownloadOpen::Folder, r"C:\Downloads\report.pdf".into()),
            ]
        );

        rt.state.clear_downloads();
        assert!(rt.state.downloads.is_empty());
    }

    #[test]
    fn downloads_persist_across_restarts() {
        let dir = temp_profile_dir("downloads");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.apply_events(vec![engine::EngineEvent::DownloadUpdated {
            id: 7,
            tab: engine::TabId(1),
            url: "https://example.com/photo.png".into(),
            path: r"C:\Downloads\photo.png".into(),
            status: engine::DownloadStatus::InProgress,
        }]);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.downloads.len(), 1);
        assert_eq!(restored.downloads[0].path, r"C:\Downloads\photo.png");
        assert_eq!(restored.downloads[0].status, DownloadStatus::Interrupted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_shelf_pauses_resumes_and_cancels() {
        let mut state = State::default();
        state.open_tab(Some("https://example.com".into()));
        drain(&mut state);
        let engine_id = state.engine.inject_download(
            engine::TabId(1),
            "https://example.com/big.bin".into(),
            r"C:\Downloads\big.bin".into(),
            engine::DownloadStatus::InProgress,
        );
        assert_ne!(engine_id, 0);
        drain(&mut state);
        assert_eq!(state.downloads.len(), 1);
        let local_id = state.downloads[0].id;
        assert_eq!(state.downloads[0].status, DownloadStatus::InProgress);

        state.pane = SidebarPane::Downloads;
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("download-pause-1").is_some());
        assert!(rt.find("download-cancel-1").is_some());
        assert!(rt.find("download-resume-1").is_none());
        assert!(rt.find("download-open-1").is_none());

        rt.state.pause_download(local_id);
        drain(&mut rt.state);
        assert_eq!(rt.state.downloads[0].status, DownloadStatus::Paused);

        let mut paused = State::default();
        paused.apply_events(vec![engine::EngineEvent::DownloadUpdated {
            id: 1,
            tab: engine::TabId(1),
            url: "https://example.com/big.bin".into(),
            path: r"C:\Downloads\big.bin".into(),
            status: engine::DownloadStatus::Paused,
        }]);
        paused.pane = SidebarPane::Downloads;
        let mut paused_rt = Runtime::new(paused, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        paused_rt.frame(0.0);
        assert!(paused_rt.find("download-resume-1").is_some());
        assert!(paused_rt.find("download-cancel-1").is_some());
        assert!(paused_rt.find("download-pause-1").is_none());

        rt.state.resume_download(local_id);
        drain(&mut rt.state);
        assert_eq!(rt.state.downloads[0].status, DownloadStatus::InProgress);

        rt.state.cancel_download(local_id);
        drain(&mut rt.state);
        assert_eq!(rt.state.downloads[0].status, DownloadStatus::Interrupted);

        let mut cancelled = State::default();
        cancelled.apply_events(vec![engine::EngineEvent::DownloadUpdated {
            id: 1,
            tab: engine::TabId(1),
            url: "https://example.com/big.bin".into(),
            path: r"C:\Downloads\big.bin".into(),
            status: engine::DownloadStatus::Interrupted,
        }]);
        cancelled.pane = SidebarPane::Downloads;
        let mut cancelled_rt =
            Runtime::new(cancelled, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        cancelled_rt.frame(0.0);
        assert!(cancelled_rt.find("download-pause-1").is_none());
        assert!(cancelled_rt.find("download-resume-1").is_none());
        assert!(cancelled_rt.find("download-cancel-1").is_none());
        assert_eq!(rt.state.engine.download_controls_requested(), 3);
    }

    #[test]
    fn paused_downloads_load_as_interrupted() {
        let dir = temp_profile_dir("paused-downloads");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.apply_events(vec![engine::EngineEvent::DownloadUpdated {
            id: 3,
            tab: engine::TabId(1),
            url: "https://example.com/paused.bin".into(),
            path: r"C:\Downloads\paused.bin".into(),
            status: engine::DownloadStatus::Paused,
        }]);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.downloads.len(), 1);
        assert_eq!(restored.downloads[0].status, DownloadStatus::Interrupted);
        let _ = std::fs::remove_dir_all(&dir);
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
    fn launch_url_from_args_accepts_http_and_html_paths() {
        assert_eq!(
            launch_url_from_args(["https://example.com/path"]),
            Some("https://example.com/path".into())
        );
        assert_eq!(
            launch_url_from_args(["--flag", "http://example.com"]),
            Some("http://example.com".into())
        );
        assert_eq!(launch_url_from_args(["readme.txt", "--hot"]), None);
        let html = launch_url_from_args([r"C:\pages\hello world.html"]).expect("html path");
        assert!(html.starts_with("file:///C:/pages/hello%20world.html"));
    }

    #[test]
    fn open_launch_url_replaces_blank_tab_or_opens_another() {
        let mut state = State::default();
        state.open_launch_url("https://launch.example/one".into());
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(
            state.active_tab().map(|tab| tab.url.as_str()),
            Some("https://launch.example/one")
        );

        state.open_launch_url("https://launch.example/two".into());
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(
            state.active_tab().map(|tab| tab.url.as_str()),
            Some("https://launch.example/two")
        );
    }

    #[test]
    fn launch_handoff_opens_http_urls_and_ignores_other_payloads() {
        let mut state = State::default();
        let (tx, rx) = mpsc::channel();
        state.attach_launch_handoff(rx);
        tx.send(Some("https://handoff.example/one".into()))
            .expect("send url");
        tx.send(Some("javascript:alert(1)".into()))
            .expect("send rejected");
        tx.send(None).expect("send ping");
        assert!(state.poll_launch_handoff());
        assert_eq!(
            state.active_tab().map(|tab| tab.url.as_str()),
            Some("https://handoff.example/one")
        );
        assert_eq!(state.tabs.len(), 1);
        assert!(!state.poll_launch_handoff());
    }

    fn mock_open_default_apps() -> Result<(), String> {
        Ok(())
    }

    fn mock_default_browser_status() -> DefaultBrowserStatus {
        DefaultBrowserStatus::Registered
    }

    #[test]
    fn default_browser_settings_button_uses_attached_host() {
        let mut state = State {
            pane: SidebarPane::Settings,
            ..State::default()
        };
        state.attach_default_browser(
            DefaultBrowserStatus::Registered,
            mock_open_default_apps,
            mock_default_browser_status,
        );
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt
            .find("settings-default-browser")
            .expect("settings-default-browser");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(
            rt.state.default_browser_status,
            DefaultBrowserStatus::Registered
        );
        assert!(rt.state.default_browser_error.is_none());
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
        rt.state
            .navigate_active("https://news.example/story".into());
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
        let state = State {
            fullscreen: true,
            ..State::default()
        };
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

    fn temp_profile_dir(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "rune-browser-{label}-{}-{}",
            std::process::id(),
            profile::now_ms()
        ))
    }

    fn drain(state: &mut State) {
        state.sync_engine();
        let events = state.engine.drain_events();
        state.apply_events(events);
    }

    #[test]
    fn visits_are_recorded_in_history() {
        let mut state = State::default();
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.history[0].url, "https://example.com/docs");
        assert_eq!(state.history[0].title, "example.com");
    }

    #[test]
    fn bookmark_toggle_and_remove() {
        let mut state = State::default();
        state.navigate_active("https://example.com".into());
        drain(&mut state);
        assert!(!state.active_bookmarked());
        state.toggle_bookmark();
        assert!(state.active_bookmarked());
        assert_eq!(state.bookmarks.len(), 1);
        state.toggle_bookmark();
        assert!(!state.active_bookmarked());
        state.toggle_bookmark();
        state.remove_bookmark("https://example.com");
        assert!(state.bookmarks.is_empty());
    }

    #[test]
    fn history_and_bookmarks_panes_render() {
        let mut state = State::default();
        state.navigate_active("https://example.com".into());
        drain(&mut state);
        state.toggle_bookmark();
        state.pane = SidebarPane::History;
        let mut history = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        history.frame(0.0);
        assert!(history.find("history-pane").is_some());
        assert!(history.find("history-row-0").is_some());

        let mut bookmarks_state = State::default();
        bookmarks_state.navigate_active("https://example.com".into());
        drain(&mut bookmarks_state);
        bookmarks_state.toggle_bookmark();
        bookmarks_state.pane = SidebarPane::Bookmarks;
        let mut bookmarks = Runtime::new(
            bookmarks_state,
            view::view,
            (1100.0, 740.0),
            Env::new(true, 2.0),
        );
        bookmarks.frame(0.0);
        assert!(bookmarks.find("bookmarks-pane").is_some());
        assert!(bookmarks.find("bookmark-row-0").is_some());
    }

    #[test]
    fn settings_tabs_history_and_bookmarks_persist() {
        let dir = temp_profile_dir("persist");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.set_adblock_enabled(false);
        state.settings.homepage = TextEdit::new("https://home.example");
        state.navigate_active("https://example.com/one".into());
        drain(&mut state);
        state.toggle_bookmark();
        state.open_tab(Some("https://example.com/two".into()));
        drain(&mut state);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert!(!restored.settings.adblock_enabled);
        assert_eq!(restored.settings.homepage.text, "https://home.example");
        assert_eq!(restored.tabs.len(), 2);
        assert_eq!(restored.tabs[0].url, "https://example.com/one");
        assert_eq!(restored.tabs[1].url, "https://example.com/two");
        assert_eq!(restored.active, 1);
        assert_eq!(restored.history.len(), 2);
        assert_eq!(restored.bookmarks.len(), 1);
        assert_eq!(restored.bookmarks[0].url, "https://example.com/one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_filter_lists_persist_and_settings_render() {
        let dir = temp_profile_dir("filters");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        assert_eq!(state.filter_lists.len(), 2);
        assert!(state.add_filter_list("https://filters.example/custom.txt"));
        assert!(!state.add_filter_list("file:///tmp/list.txt"));
        assert_eq!(
            state.filter_list_error.as_deref(),
            Some("Enter an http or https list URL.")
        );
        state.toggle_filter_list(adblock::EASYPRIVACY_ID);
        assert!(
            state
                .filter_lists
                .iter()
                .any(|item| item.id == adblock::EASYPRIVACY_ID && !item.enabled)
        );
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.filter_lists.len(), 3);
        assert!(
            restored
                .filter_lists
                .iter()
                .any(|item| item.url == "https://filters.example/custom.txt")
        );
        assert!(
            restored
                .filter_lists
                .iter()
                .any(|item| item.id == adblock::EASYPRIVACY_ID && !item.enabled)
        );
        restored.remove_filter_list(&adblock::custom_list_id(
            "https://filters.example/custom.txt",
        ));
        assert_eq!(restored.filter_lists.len(), 2);

        restored.pane = SidebarPane::Settings;
        restored.set_settings_section(SettingsSection::Advanced);
        let mut rt = Runtime::new(restored, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-pane").is_some());
        assert!(rt.find("settings-nav-advanced").is_some());
        assert!(rt.find("settings-filter-refresh").is_some());
        assert!(rt.find("settings-filter-url").is_some());
        assert!(rt.find("settings-filter-add").is_some());
        assert!(rt.find("settings-filter-0").is_some());
        assert!(rt.find("settings-about").is_some());
        assert!(rt.find("settings-theme").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_choice_persists_and_resolves() {
        assert!(!profile::ThemeChoice::Light.is_dark(true));
        assert!(profile::ThemeChoice::Dark.is_dark(false));
        assert!(profile::ThemeChoice::System.is_dark(true));
        assert!(!profile::ThemeChoice::System.is_dark(false));

        let dir = temp_profile_dir("theme");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.set_theme(profile::ThemeChoice::Light);
        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.settings.theme, profile::ThemeChoice::Light);
        restored.pane = SidebarPane::Settings;
        restored.set_settings_section(SettingsSection::Appearance);
        let mut rt = Runtime::new(restored, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-theme").is_some());
        assert!(rt.find("settings-home").is_none());
        assert!(rt.find("new-tab-page").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_sections_render_and_switch() {
        let state = State {
            pane: SidebarPane::Settings,
            ..State::default()
        };
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-nav-general").is_some());
        assert!(rt.find("settings-nav-appearance").is_some());
        assert!(rt.find("settings-nav-privacy").is_some());
        assert!(rt.find("settings-nav-data").is_some());
        assert!(rt.find("settings-nav-advanced").is_some());
        assert!(rt.find("settings-nav-extensions").is_some());
        assert!(rt.find("settings-home").is_some());
        assert!(rt.find("settings-search").is_some());
        assert!(rt.find("settings-new-tab").is_some());
        assert!(rt.find("settings-startup").is_some());
        assert!(rt.find("settings-search-preset").is_some());
        assert!(rt.find("settings-downloads-dir").is_some());
        assert!(rt.find("settings-ask-download-save-as").is_some());
        assert!(rt.find("settings-default-browser").is_some());
        assert!(rt.find("settings-default-browser-status").is_some());
        assert!(rt.find("settings-theme").is_none());
        assert!(rt.find("settings-adblock").is_none());
        assert!(rt.find("settings-filter-refresh").is_none());

        let (x, y) = rt
            .find("settings-nav-privacy")
            .expect("settings-nav-privacy");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_section, SettingsSection::Privacy);
        assert!(rt.find("settings-adblock").is_some());
        assert!(rt.find("settings-cosmetic").is_some());
        assert!(rt.find("settings-https-only").is_some());
        assert!(rt.find("settings-block-popups").is_some());
        assert!(rt.find("settings-tracking-prevention").is_some());
        assert!(rt.find("settings-paused-empty").is_some());
        assert!(rt.find("settings-home").is_none());

        let (x, y) = rt.find("settings-nav-data").expect("settings-nav-data");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_section, SettingsSection::Data);
        assert!(rt.find("settings-clear-history").is_some());
        assert!(rt.find("settings-clear-bookmarks").is_some());
        assert!(rt.find("settings-clear-cookies").is_some());
        assert!(rt.find("settings-clear-cookies-note").is_some());
        assert!(rt.find("settings-clear-browsing-data").is_some());
        assert!(rt.find("settings-clear-browsing-data-note").is_some());
        assert!(rt.find("settings-reset").is_some());
        assert!(rt.find("settings-export-path").is_some());
        assert!(rt.find("settings-export").is_some());
        assert!(rt.find("settings-import-path").is_some());
        assert!(rt.find("settings-import").is_some());
        assert!(rt.find("settings-adblock").is_none());

        let (x, y) = rt
            .find("settings-nav-appearance")
            .expect("settings-nav-appearance");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_section, SettingsSection::Appearance);
        assert!(rt.find("settings-theme").is_some());
        assert!(rt.find("settings-zoom").is_some());
        assert!(rt.find("settings-font-size").is_some());

        let (x, y) = rt
            .find("settings-nav-advanced")
            .expect("settings-nav-advanced");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.settings_section, SettingsSection::Advanced);
        assert!(rt.find("settings-filter-interval").is_some());
    }

    #[test]
    fn paused_hosts_can_be_removed_from_settings() {
        let dir = temp_profile_dir("paused");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.navigate_active("https://news.example/story".into());
        drain(&mut state);
        state.pause_active_host(true);
        assert!(state.adblocker.is_paused("news.example"));
        assert_eq!(
            state.settings.paused_hosts,
            vec!["news.example".to_string()]
        );
        state.remove_paused_host("news.example");
        assert!(!state.adblocker.is_paused("news.example"));
        assert!(state.settings.paused_hosts.is_empty());

        state.pause_active_host(true);
        state.persist_if_changed();
        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert!(restored.adblocker.is_paused("news.example"));
        restored.remove_paused_host("news.example");
        let mut again = State::default();
        again.enable_persistence(dir.clone());
        assert!(!again.adblocker.is_paused("news.example"));
        assert!(again.settings.paused_hosts.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_actions_clear_and_reset_keep_library() {
        let mut state = State::default();
        state.navigate_active("https://example.com".into());
        drain(&mut state);
        state.toggle_bookmark();
        state.set_theme(profile::ThemeChoice::Dark);
        state.set_adblock_enabled(false);
        state.set_default_zoom(150);
        state.set_https_only(true);
        state.set_block_popups(true);
        state.set_tracking_prevention_level(profile::TrackingPreventionLevel::Strict);
        state.settings.homepage = TextEdit::new("https://home.example");
        assert!(state.add_filter_list("https://filters.example/custom.txt"));
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.bookmarks.len(), 1);

        state.clear_bookmarks();
        assert!(state.bookmarks.is_empty());
        assert_eq!(state.history.len(), 1);

        state.toggle_bookmark();
        state.reset_settings();
        assert_eq!(state.settings.theme, profile::ThemeChoice::System);
        assert!(state.settings.adblock_enabled);
        assert_eq!(state.settings.default_zoom_percent, 100);
        assert_eq!(state.settings.font_size, profile::FontSizeChoice::Medium);
        assert!(!state.settings.https_only);
        assert!(!state.settings.block_popups);
        assert_eq!(
            state.settings.tracking_prevention_level,
            profile::TrackingPreventionLevel::Balanced
        );
        assert_eq!(
            state.settings.filter_refresh_interval,
            profile::FilterRefreshInterval::Manual
        );
        assert!(state.settings.downloads_dir.text.is_empty());
        assert!(!state.settings.ask_download_save_as);
        assert_eq!(state.settings.homepage.text, DEFAULT_HOME);
        assert_eq!(
            state.settings.search_preset,
            profile::SearchEnginePreset::DuckDuckGo
        );
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.bookmarks.len(), 1);
        assert_eq!(state.filter_lists.len(), 3);
        assert_eq!(state.engine.cookies_cleared(), 0);
        assert_eq!(state.engine.browsing_data_cleared(), 0);

        state.pane = SidebarPane::Settings;
        state.set_settings_section(SettingsSection::Data);
        state.request_settings_action(SettingsAction::ClearCookies);
        assert_eq!(state.settings_confirm, Some(SettingsAction::ClearCookies));
        assert_eq!(state.engine.cookies_cleared(), 0);
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-confirm-cancel").is_some());
        let mut state = rt.state;
        state.request_settings_action(SettingsAction::ClearCookies);
        assert!(state.settings_confirm.is_none());
        assert_eq!(state.engine.cookies_cleared(), 1);
        assert_eq!(
            state.settings_profile_status.as_deref(),
            Some("Cookies cleared, including first-party cookies. Sites may sign you out.")
        );

        state.request_settings_action(SettingsAction::ClearBrowsingData);
        state.cancel_settings_action();
        assert_eq!(state.engine.browsing_data_cleared(), 0);
        state.request_settings_action(SettingsAction::ClearBrowsingData);
        state.request_settings_action(SettingsAction::ClearBrowsingData);
        assert_eq!(state.engine.browsing_data_cleared(), 1);
        assert_eq!(state.engine.cookies_cleared(), 2);
        assert_eq!(
            state.settings_profile_status.as_deref(),
            Some("Browsing data cleared, including cookies, cache, and site storage.")
        );
    }

    #[test]
    fn startup_homepage_skips_session_restore() {
        let dir = temp_profile_dir("startup");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.settings.homepage = TextEdit::new("https://home.example");
        state.navigate_active("https://example.com/one".into());
        drain(&mut state);
        state.open_tab(Some("https://example.com/two".into()));
        drain(&mut state);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.tabs.len(), 2);

        let mut homepage_state = State::default();
        homepage_state.enable_persistence(dir.clone());
        homepage_state.set_startup_behavior(profile::StartupBehavior::Homepage);
        homepage_state.settings.homepage = TextEdit::new("https://home.example");
        homepage_state.persist_if_changed();

        let mut started = State::default();
        started.enable_persistence(dir.clone());
        assert_eq!(started.tabs.len(), 1);
        assert_eq!(
            started.active_tab().map(|t| t.url.as_str()),
            Some("https://home.example")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_presets_and_custom_template_validation() {
        let mut state = State::default();
        state.apply_search_preset(profile::SearchEnginePreset::Google);
        assert_eq!(
            state.settings.search_engine_url.text,
            "https://www.google.com/search?q={}"
        );
        assert_eq!(
            state.settings.search_preset,
            profile::SearchEnginePreset::Google
        );
        state.apply_search_preset(profile::SearchEnginePreset::Custom);
        assert!(state.set_custom_search_template("https://search.example/?q={}"));
        assert_eq!(
            state.settings.search_engine_url.text,
            "https://search.example/?q={}"
        );
        assert!(!state.set_custom_search_template("https://search.example/search"));
        assert_eq!(
            state.settings.search_engine_url.text,
            "https://search.example/?q={}"
        );
        assert!(state.settings_search_error.is_some());
        assert!(!state.set_custom_search_template("ftp://search.example/?q={}"));
        assert_eq!(
            state.settings.search_engine_url.text,
            "https://search.example/?q={}"
        );
    }

    #[test]
    fn new_tab_behavior_honors_homepage() {
        let mut state = State::default();
        state.open_new_tab();
        assert_eq!(state.tabs.len(), 2);
        assert!(state.active_tab().unwrap().is_new_tab);

        state.settings.homepage = TextEdit::new("https://home.example");
        state.set_new_tab_behavior(profile::NewTabBehavior::Homepage);
        state.open_new_tab();
        drain(&mut state);
        assert_eq!(state.tabs.len(), 3);
        assert_eq!(
            state.active_tab().map(|t| t.url.as_str()),
            Some("https://home.example")
        );
        assert!(!state.active_tab().unwrap().is_new_tab);
    }

    #[test]
    fn new_settings_fields_persist() {
        let dir = temp_profile_dir("settings-fields");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.set_startup_behavior(profile::StartupBehavior::Homepage);
        state.set_new_tab_behavior(profile::NewTabBehavior::Homepage);
        state.apply_search_preset(profile::SearchEnginePreset::Brave);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(
            restored.settings.startup_behavior,
            profile::StartupBehavior::Homepage
        );
        assert_eq!(
            restored.settings.new_tab_behavior,
            profile::NewTabBehavior::Homepage
        );
        assert_eq!(
            restored.settings.search_preset,
            profile::SearchEnginePreset::Brave
        );
        assert_eq!(
            restored.settings.search_engine_url.text,
            "https://search.brave.com/search?q={}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn execute_script_sends_to_active_tab() {
        let mut state = State::default();
        state.navigate_active("https://example.com".into());
        drain(&mut state);
        state.execute_script("document.title");
        drain(&mut state);
        assert!(state.engine_error.is_none());
        assert!(state.active_tab().is_some());
    }

    #[test]
    fn web_message_events_are_collected() {
        let mut state = State::default();
        let tab = TabId(state.active_tab().unwrap().id);
        state.apply_events(vec![EngineEvent::WebMessage {
            tab,
            json: r#"{"ok":true}"#.into(),
        }]);
        assert_eq!(state.web_messages, vec![(tab.0, r#"{"ok":true}"#.into())]);
    }

    fn hello_world_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("extensions")
            .join("examples")
            .join("hello-world")
    }

    fn chrome_mv3_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("extensions")
            .join("examples")
            .join("chrome-mv3")
    }

    #[test]
    fn extensions_install_toggle_inject_and_persist() {
        let dir = temp_profile_dir("extensions");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        assert!(!state.install_extension_from_path("https://example.com/ext"));
        assert_eq!(
            state.extension_error.as_deref(),
            Some("Install from a local folder. Remote URLs are not allowed.")
        );
        let path = hello_world_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        assert_eq!(state.extensions.len(), 1);
        assert!(!state.extensions[0].enabled);
        let id = state.extensions[0].id.clone();
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        state.toggle_extension(&id);
        assert!(state.extensions[0].enabled);
        state.navigate_active("https://example.com/again".into());
        drain(&mut state);
        state.persist_if_changed();

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        assert_eq!(restored.extensions.len(), 1);
        assert!(restored.extensions[0].enabled);
        restored.reset_extension_storage(&id);
        restored.remove_extension(&id);
        assert!(restored.extensions.is_empty());

        restored.pane = SidebarPane::Settings;
        restored.set_settings_section(SettingsSection::Extensions);
        let mut rt = Runtime::new(restored, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-nav-extensions").is_some());
        assert!(rt.find("settings-ext-warning").is_some());
        assert!(rt.find("settings-ext-empty").is_some());
        assert!(rt.find("settings-ext-path").is_some());
        assert!(rt.find("settings-ext-install").is_some());
        assert!(rt.find("settings-ext-error").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enabled_extension_injects_after_navigation() {
        let mut state = State::default();
        let path = hello_world_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.toggle_extension(&id);
        state.navigate_active("https://example.com/hello".into());
        drain(&mut state);
        assert!(state.engine_error.is_none());
        assert!(state.active_tab().is_some());
    }

    #[test]
    fn chrome_mv3_installs_disabled_and_injects_only_content_scripts() {
        let dir = temp_profile_dir("chrome-mv3");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        let path = chrome_mv3_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        assert_eq!(state.extensions.len(), 1);
        let item = state.extensions[0].clone();
        assert!(
            !item.enabled,
            "Chrome installs start disabled like Rune ones"
        );
        assert_eq!(item.manifest_origin, "Chrome MV3");
        assert!(item.load_warnings.is_empty());
        assert!(item.permissions.iter().any(|p| p == "storage"));
        assert!(
            item.source_hash
                .as_deref()
                .is_some_and(|hash| hash.starts_with("sha256:")),
            "{item:?}"
        );
        let summary = state.extension_source_summary(&item);
        assert!(
            summary.contains("Chrome MV3 (content scripts only)"),
            "{summary}"
        );

        // Disabled: nothing injects. Enabled: matching page injects, excluded page does not.
        assert!(
            state
                .extension_scripts_for("https://example.com/page")
                .is_empty()
        );
        let id = item.id.clone();
        state.toggle_extension(&id);
        let scripts = state.extension_scripts_for("https://example.com/page");
        assert!(
            scripts.iter().any(|s| s.contains("data-rune-chrome-mv3")),
            "{scripts:?}"
        );
        assert!(
            state
                .extension_scripts_for("https://example.com/admin/panel")
                .is_empty()
        );

        // The copied install keeps manifest.json (no rune-extension.json),
        // and export re-packages it as a loadable .rune-ext.zip.
        let installed = std::path::PathBuf::from(&item.install_path);
        assert!(installed.join("manifest.json").is_file());
        assert!(state.export_extension(&id));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chrome_unsupported_features_are_stored_as_load_warnings() {
        let src = temp_profile_dir("chrome-warnings-src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Warn MV3","version":"1.0.0","background":{"service_worker":"sw.js"},"action":{"default_popup":"popup.html"},"content_scripts":[{"matches":["https://example.com/*"],"js":["content.js"]}]}"#,
        )
        .unwrap();
        std::fs::write(src.join("content.js"), "window.__warn=1;").unwrap();
        let mut state = State::default();
        assert!(state.install_extension_from_path(src.to_str().unwrap()));
        let item = state.extensions[0].clone();
        assert_eq!(item.manifest_origin, "Chrome MV3");
        assert!(
            item.load_warnings
                .iter()
                .any(|w| w.contains("\"background\"")),
            "{:?}",
            item.load_warnings
        );
        assert!(
            item.load_warnings.iter().any(|w| w.contains("\"action\"")),
            "{:?}",
            item.load_warnings
        );
        let summary = state.extension_source_summary(&item);
        assert!(summary.contains("background"), "{summary}");
        assert!(summary.contains("content scripts only"), "{summary}");
        let _ = std::fs::remove_dir_all(&src);
    }

    #[test]
    fn extensions_section_lists_installed_row() {
        let mut state = State::default();
        let path = hello_world_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        state.pane = SidebarPane::Settings;
        state.set_settings_section(SettingsSection::Extensions);
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-ext-0").is_some());
        assert!(rt.find("settings-ext-toggle-0").is_some());
        assert!(rt.find("settings-ext-error").is_some());
        assert!(rt.find("settings-ext-0").is_some());
    }

    fn request_rules_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("extensions")
            .join("examples")
            .join("request-rules")
    }

    #[test]
    fn extension_rules_block_until_disabled() {
        let mut state = State::default();
        let path = request_rules_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        assert!(
            !state
                .adblocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://news.example/",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        state.toggle_extension(&id);
        assert!(
            state
                .adblocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://news.example/",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        assert_eq!(
            state.adblocker.check_request(
                "https://cdn.rules.test/app.js",
                "https://news.example/",
                "script",
                "news.example",
            ),
            adblock::BlockDecision::Allow
        );
        state.toggle_extension(&id);
        assert!(
            !state
                .adblocker
                .check_request(
                    "https://ads.rules.test/pixel",
                    "https://news.example/",
                    "image",
                    "news.example",
                )
                .is_block()
        );
    }

    #[test]
    fn extensions_popup_lists_toggle_and_rules() {
        let mut state = State::default();
        let path = request_rules_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.toggle_extension(&id);
        state.extensions_open = true;
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("extensions-button").is_some());
        assert!(rt.find("extensions-count").is_some());
        assert!(rt.find("extensions-popup-status").is_some());
        assert!(rt.find("extensions-popup-toggle-0").is_some());
        assert!(rt.find("extensions-popup-rules-0").is_some());
        assert!(rt.find("extensions-popup-settings").is_some());

        let (x, y) = rt.find("extensions-button").expect("extensions-button");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.extensions_open);
    }

    #[test]
    fn settings_extensions_show_rule_summary() {
        let mut state = State::default();
        let path = request_rules_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        state.pane = SidebarPane::Settings;
        state.set_settings_section(SettingsSection::Extensions);
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-ext-0").is_some());
        assert!(
            rt.state
                .extension_rule_summary(&rt.state.extensions[0])
                .contains("ads.rules.test")
        );
    }

    fn context_actions_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("extensions")
            .join("examples")
            .join("context-actions")
    }

    #[test]
    fn scoped_extension_rules_block_only_matching_pages() {
        let mut state = State::default();
        let path = request_rules_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.toggle_extension(&id);
        assert!(
            state
                .adblocker
                .check_request(
                    "https://scoped.rules.test/pixel",
                    "https://news.example/story",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        assert!(
            !state
                .adblocker
                .check_request(
                    "https://scoped.rules.test/pixel",
                    "https://shop.example/",
                    "image",
                    "shop.example",
                )
                .is_block()
        );
        // The fixture pattern is https-only; http pages are out of scope.
        assert!(
            !state
                .adblocker
                .check_request(
                    "https://scoped.rules.test/pixel",
                    "http://news.example/story",
                    "image",
                    "news.example",
                )
                .is_block()
        );
        assert!(
            state
                .extension_rule_summary(&state.extensions[0])
                .contains("scoped.rules.test (on https://news.example/*)")
        );
    }

    #[test]
    fn popup_actions_match_tab_and_execute_script() {
        let mut state = State::default();
        let path = context_actions_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        state.extensions_open = true;
        let mut disabled = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        disabled.frame(0.0);
        assert!(disabled.find("extensions-popup-action-0-0").is_none());

        let mut state = disabled.state;
        state.toggle_extension(&id);
        state.extensions_open = true;
        let mut shown = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        shown.frame(0.0);
        assert!(shown.find("extensions-popup-action-0-0").is_some());

        let mut state = shown.state;
        state.navigate_active("https://other.test/".into());
        drain(&mut state);
        state.extensions_open = true;
        let mut hidden = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        hidden.frame(0.0);
        assert!(hidden.find("extensions-popup-action-0-0").is_none());

        let mut state = hidden.state;
        state.navigate_active("https://example.com/again".into());
        drain(&mut state);
        state.extensions_open = true;
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt
            .find("extensions-popup-action-0-0")
            .expect("extensions-popup-action-0-0");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(!rt.state.extensions_open);
        drain(&mut rt.state);
        assert!(
            rt.state
                .engine
                .executed_scripts()
                .iter()
                .any(|(_, script)| script.contains("data-rune-action"))
        );
    }

    #[test]
    fn run_extension_action_is_noop_when_disabled_or_unmatched() {
        let mut state = State::default();
        let path = context_actions_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        let before = state.engine.executed_scripts().len();
        state.run_extension_action(&id, "Mark page");
        assert_eq!(state.engine.executed_scripts().len(), before);

        state.toggle_extension(&id);
        state.navigate_active("https://other.test/".into());
        drain(&mut state);
        let before = state.engine.executed_scripts().len();
        state.run_extension_action(&id, "Mark page");
        assert_eq!(state.engine.executed_scripts().len(), before);
        assert!(state.engine_error.is_none());
    }

    #[test]
    fn context_menu_items_sync_with_tab_url_and_enabled_state() {
        let mut state = State::default();
        let path = context_actions_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        let tab = TabId(state.active_tab().unwrap().id);
        // Installed disabled: no native entries.
        assert!(state.engine.context_menu_items(tab).is_empty());

        state.toggle_extension(&id);
        let items = state.engine.context_menu_items(tab);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Mark page");

        state.navigate_active("https://other.test/".into());
        drain(&mut state);
        assert!(state.engine.context_menu_items(tab).is_empty());

        state.navigate_active("https://example.com/again".into());
        drain(&mut state);
        assert_eq!(state.engine.context_menu_items(tab).len(), 1);

        state.remove_extension(&id);
        assert!(state.engine.context_menu_items(tab).is_empty());
    }

    #[test]
    fn context_menu_selection_runs_action_and_noops_when_stale() {
        let mut state = State::default();
        let path = context_actions_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        let id = state.extensions[0].id.clone();
        state.toggle_extension(&id);
        state.navigate_active("https://example.com/docs".into());
        drain(&mut state);
        let tab = TabId(state.active_tab().unwrap().id);
        let entry_id = state.engine.context_menu_items(tab)[0].id.clone();

        let before = state.engine.executed_scripts().len();
        state.apply_events(vec![EngineEvent::ContextMenuItemSelected {
            tab,
            id: "unknown".into(),
        }]);
        assert_eq!(state.engine.executed_scripts().len(), before);

        state.apply_events(vec![EngineEvent::ContextMenuItemSelected {
            tab,
            id: entry_id.clone(),
        }]);
        assert!(
            state
                .engine
                .executed_scripts()
                .iter()
                .any(|(_, script)| script.contains("data-rune-action"))
        );

        state.toggle_extension(&id);
        let before = state.engine.executed_scripts().len();
        state.apply_events(vec![EngineEvent::ContextMenuItemSelected {
            tab,
            id: entry_id,
        }]);
        assert_eq!(state.engine.executed_scripts().len(), before);
        assert!(state.engine_error.is_none());
    }

    #[test]
    fn settings_extensions_show_action_summary() {
        let mut state = State::default();
        let path = context_actions_dir();
        assert!(state.install_extension_from_path(path.to_str().unwrap()));
        state.pane = SidebarPane::Settings;
        state.set_settings_section(SettingsSection::Extensions);
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-ext-0").is_some());
        assert!(
            rt.state
                .extension_action_summary(&rt.state.extensions[0])
                .contains("Mark page")
        );
    }

    #[test]
    fn extensions_install_from_zip_and_export() {
        let dir = temp_profile_dir("ext-zip");
        let zip_path = dir.join("hello-world.rune-ext.zip");
        std::fs::create_dir_all(&dir).unwrap();
        let packed = extensions::package_extension_dir(&hello_world_dir(), &zip_path).unwrap();
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        assert!(state.install_extension_from_path(zip_path.to_str().unwrap()));
        assert_eq!(state.extensions.len(), 1);
        assert_eq!(
            state.extensions[0].source_hash.as_deref(),
            Some(packed.as_str())
        );
        let loaded =
            extensions::load_from_dir(std::path::Path::new(&state.extensions[0].install_path))
                .unwrap();
        assert_eq!(
            packed,
            extensions::extension_content_hash(
                std::path::Path::new(&state.extensions[0].install_path),
                &loaded.manifest
            )
            .unwrap()
        );
        let id = state.extensions[0].id.clone();
        assert!(state.export_extension(&id));
        let message = state
            .extension_export_message
            .clone()
            .expect("export message");
        assert!(message.contains(&packed));
        let export_path = dir
            .join("extensions-export")
            .join(format!("{}-1.0.0.rune-ext.zip", id));
        assert!(export_path.is_file());
        state.pane = SidebarPane::Settings;
        state.set_settings_section(SettingsSection::Extensions);
        let mut rt = Runtime::new(state, view::view, (1100.0, 740.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("settings-ext-export-0").is_some());
        assert!(rt.find("settings-ext-export-msg").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn https_upgrade_and_filter_refresh_due() {
        assert_eq!(
            upgrade_to_https("http://example.com/path", true),
            "https://example.com/path"
        );
        assert_eq!(
            upgrade_to_https("http://localhost:3000/", true),
            "http://localhost:3000/"
        );
        assert_eq!(
            upgrade_to_https("https://example.com", true),
            "https://example.com"
        );
        assert_eq!(
            upgrade_to_https("file:///tmp/page.html", true),
            "file:///tmp/page.html"
        );
        assert_eq!(upgrade_to_https("about:blank", true), "about:blank");
        assert_eq!(
            upgrade_to_https("http://example.com", false),
            "http://example.com"
        );

        assert!(!filter_refresh_due(None, None, 10));
        assert!(filter_refresh_due(Some(24), None, 10));
        assert!(!filter_refresh_due(
            Some(24),
            Some(1_000),
            1_000 + 3_600_000
        ));
        assert!(filter_refresh_due(
            Some(24),
            Some(1_000),
            1_000 + 24 * 3_600_000
        ));
    }

    #[test]
    fn settings_followups_persist_and_reach_engine() {
        let dir = temp_profile_dir("followups");
        let mut state = State::default();
        state.enable_persistence(dir.clone());
        state.set_default_zoom(125);
        state.set_font_size(profile::FontSizeChoice::Large);
        state.set_https_only(true);
        state.set_block_popups(true);
        state.set_filter_refresh_interval(profile::FilterRefreshInterval::Weekly);
        state.settings.downloads_dir = TextEdit::new(r"C:\Downloads\Rune");
        state.commit_downloads_dir();
        state.set_ask_download_save_as(true);
        state.set_tracking_prevention_level(profile::TrackingPreventionLevel::Strict);
        assert_eq!(state.engine.zoom_factor(), 1.25);
        assert_eq!(state.engine.font_size_percent(), 110);
        assert!(state.engine.https_only());
        assert!(state.engine.block_popups());
        assert_eq!(
            state.engine.tracking_prevention_level(),
            engine::TrackingPreventionLevel::Strict
        );
        assert_eq!(
            state.engine.download_dir(),
            Some(std::path::PathBuf::from(r"C:\Downloads\Rune"))
        );
        assert!(state.engine.ask_download_save_as());

        state.navigate_active("http://example.com/docs".into());
        drain(&mut state);
        assert_eq!(
            state.active_tab().map(|tab| tab.url.as_str()),
            Some("https://example.com/docs")
        );
        state.navigate_active("http://localhost:3000/".into());
        drain(&mut state);
        assert_eq!(
            state.active_tab().map(|tab| tab.url.as_str()),
            Some("http://localhost:3000/")
        );

        let mut restored = State::default();
        restored.enable_persistence(dir.clone());
        restored.push_engine_settings();
        assert_eq!(restored.settings.default_zoom_percent, 125);
        assert_eq!(restored.settings.font_size, profile::FontSizeChoice::Large);
        assert!(restored.settings.https_only);
        assert!(restored.settings.block_popups);
        assert_eq!(
            restored.settings.filter_refresh_interval,
            profile::FilterRefreshInterval::Weekly
        );
        assert_eq!(restored.settings.downloads_dir.text, r"C:\Downloads\Rune");
        assert!(restored.settings.ask_download_save_as);
        assert!(restored.engine.ask_download_save_as());
        assert_eq!(
            restored.settings.tracking_prevention_level,
            profile::TrackingPreventionLevel::Strict
        );
        assert_eq!(
            restored.engine.tracking_prevention_level(),
            engine::TrackingPreventionLevel::Strict
        );
        assert_eq!(restored.engine.zoom_factor(), 1.25);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_export_import_roundtrip() {
        let dir = temp_profile_dir("export");
        std::fs::create_dir_all(&dir).unwrap();
        let export_path = dir.join("exported-profile.json");
        let mut state = State::default();
        state.enable_persistence(dir.join("live"));
        state.set_theme(profile::ThemeChoice::Dark);
        state.set_default_zoom(150);
        state.settings_export_path = TextEdit::new(export_path.to_string_lossy().as_ref());
        state.export_profile_to_path();
        assert!(state.settings_profile_error.is_none());
        assert!(export_path.is_file());

        state.set_theme(profile::ThemeChoice::Light);
        state.set_default_zoom(75);
        state.settings_import_path = TextEdit::new(export_path.to_string_lossy().as_ref());
        state.request_settings_action(SettingsAction::ImportProfile);
        assert_eq!(state.settings_confirm, Some(SettingsAction::ImportProfile));
        assert_eq!(state.settings.theme, profile::ThemeChoice::Light);
        state.request_settings_action(SettingsAction::ImportProfile);
        assert_eq!(state.settings.theme, profile::ThemeChoice::Dark);
        assert_eq!(state.settings.default_zoom_percent, 150);
        assert!(
            state
                .settings_profile_status
                .as_deref()
                .is_some_and(|text| text.contains("not copied"))
        );

        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{nope").unwrap();
        state.settings_import_path = TextEdit::new(bad.to_string_lossy().as_ref());
        state.import_profile_from_path();
        assert!(state.settings_profile_error.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
