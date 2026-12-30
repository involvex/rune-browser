//! In-memory engine for headless UI tests and non-Windows fallbacks.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use adblock::AdBlocker;
use rune::{NativeView, Waker};

use crate::{
    BrowserEngine, ContextMenuEntry, DownloadStatus, EngineCommand, EngineEvent, TabId,
    TrackingPreventionLevel,
};

struct MockDownload {
    tab: TabId,
    url: String,
    path: String,
    status: DownloadStatus,
}

#[derive(Default)]
struct MockTab {
    url: String,
    title: String,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    history: Vec<String>,
    index: usize,
    visible: bool,
    find_query: String,
    find_matches: i32,
    find_active: i32,
}

/// Records commands and synthesizes navigation events without a real webview.
pub struct MockEngine {
    tabs: HashMap<TabId, MockTab>,
    focused: Option<TabId>,
    events: Vec<EngineEvent>,
    waker: Option<Waker>,
    adblocker: Option<Arc<AdBlocker>>,
    pub commands: Vec<EngineCommand>,
    /// Scripts received through [`EngineCommand::ExecuteScript`], in order.
    pub executed_scripts: Vec<(TabId, String)>,
    /// Context-menu entries received through [`EngineCommand::SetContextMenuItems`].
    pub context_menus: HashMap<TabId, Vec<ContextMenuEntry>>,
    pub zoom_factor: f64,
    pub font_size_percent: u16,
    pub https_only: bool,
    pub block_popups: bool,
    pub download_dir: Option<PathBuf>,
    pub ask_download_save_as: bool,
    pub tracking_prevention_level: TrackingPreventionLevel,
    pub cookies_cleared: u32,
    pub browsing_data_cleared: u32,
    pub prints_requested: u32,
    pub download_controls_requested: u32,
    next_download_id: u64,
    downloads: HashMap<u64, MockDownload>,
}

impl Default for MockEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MockEngine {
    pub fn new() -> Self {
        Self {
            tabs: HashMap::new(),
            focused: None,
            events: Vec::new(),
            waker: None,
            adblocker: None,
            commands: Vec::new(),
            executed_scripts: Vec::new(),
            context_menus: HashMap::new(),
            zoom_factor: 1.0,
            font_size_percent: 100,
            https_only: false,
            block_popups: false,
            download_dir: None,
            ask_download_save_as: false,
            tracking_prevention_level: TrackingPreventionLevel::Balanced,
            cookies_cleared: 0,
            browsing_data_cleared: 0,
            prints_requested: 0,
            download_controls_requested: 0,
            next_download_id: 1,
            downloads: HashMap::new(),
        }
    }

    /// Push a fake context-menu selection for headless tests.
    pub fn inject_context_menu_selection(&mut self, tab: TabId, id: impl Into<String>) {
        self.push(EngineEvent::ContextMenuItemSelected { tab, id: id.into() });
    }

    /// Push a fake page-to-host message for headless tests.
    pub fn inject_web_message(&mut self, tab: TabId, json: impl Into<String>) {
        self.push(EngineEvent::WebMessage {
            tab,
            json: json.into(),
        });
    }

    /// Push a fake download update for headless tests. Returns the download id.
    pub fn inject_download(
        &mut self,
        tab: TabId,
        url: impl Into<String>,
        path: impl Into<String>,
        status: DownloadStatus,
    ) -> u64 {
        let id = self.next_download_id;
        self.next_download_id = self.next_download_id.saturating_add(1);
        let url = url.into();
        let path = path.into();
        self.downloads.insert(
            id,
            MockDownload {
                tab,
                url: url.clone(),
                path: path.clone(),
                status,
            },
        );
        self.push(EngineEvent::DownloadUpdated {
            id,
            tab,
            url,
            path,
            status,
        });
        id
    }

    /// Push another update for an existing fake download.
    pub fn inject_download_update(
        &mut self,
        id: u64,
        tab: TabId,
        url: impl Into<String>,
        path: impl Into<String>,
        status: DownloadStatus,
    ) {
        let url = url.into();
        let path = path.into();
        self.downloads.insert(
            id,
            MockDownload {
                tab,
                url: url.clone(),
                path: path.clone(),
                status,
            },
        );
        self.push(EngineEvent::DownloadUpdated {
            id,
            tab,
            url,
            path,
            status,
        });
    }

    fn control_download(&mut self, id: u64, next: DownloadStatus) {
        self.download_controls_requested = self.download_controls_requested.saturating_add(1);
        let Some(download) = self.downloads.get_mut(&id) else {
            return;
        };
        let allowed = match next {
            DownloadStatus::Paused => download.status == DownloadStatus::InProgress,
            DownloadStatus::InProgress => download.status == DownloadStatus::Paused,
            DownloadStatus::Interrupted => {
                download.status == DownloadStatus::InProgress
                    || download.status == DownloadStatus::Paused
            }
            DownloadStatus::Completed => false,
        };
        if !allowed {
            return;
        }
        download.status = next;
        let tab = download.tab;
        let url = download.url.clone();
        let path = download.path.clone();
        self.push(EngineEvent::DownloadUpdated {
            id,
            tab,
            url,
            path,
            status: next,
        });
    }

    fn push(&mut self, event: EngineEvent) {
        self.events.push(event);
        if let Some(waker) = &self.waker {
            waker();
        }
    }

    fn tab_mut(&mut self, id: TabId) -> &mut MockTab {
        self.tabs.entry(id).or_default()
    }

    fn start_find(&mut self, tab: TabId, query: String) {
        let query = query.trim().to_string();
        if query.is_empty() {
            self.stop_find(tab);
            return;
        }
        let (match_count, active_index) = {
            let state = self.tab_mut(tab);
            state.find_query = query.clone();
            state.find_matches = count_find_matches(&state.url, &state.title, &query);
            state.find_active = if state.find_matches > 0 { 1 } else { -1 };
            (state.find_matches, state.find_active)
        };
        self.push(EngineEvent::FindResult {
            tab,
            match_count,
            active_index,
        });
    }

    fn step_find(&mut self, tab: TabId, delta: i32) {
        let (match_count, active_index) = {
            let state = self.tab_mut(tab);
            if state.find_query.is_empty() || state.find_matches <= 0 {
                return;
            }
            let count = state.find_matches;
            let current = if state.find_active < 1 {
                1
            } else {
                state.find_active
            };
            state.find_active = ((current - 1 + delta).rem_euclid(count)) + 1;
            (state.find_matches, state.find_active)
        };
        self.push(EngineEvent::FindResult {
            tab,
            match_count,
            active_index,
        });
    }

    fn stop_find(&mut self, tab: TabId) {
        {
            let state = self.tab_mut(tab);
            state.find_query.clear();
            state.find_matches = 0;
            state.find_active = -1;
        }
        self.push(EngineEvent::FindResult {
            tab,
            match_count: 0,
            active_index: -1,
        });
    }
}

fn count_find_matches(url: &str, title: &str, query: &str) -> i32 {
    let haystack = format!("{url} {title}").to_ascii_lowercase();
    let needle = query.to_ascii_lowercase();
    if needle.is_empty() {
        return 0;
    }
    i32::try_from(haystack.matches(&needle).count()).unwrap_or(i32::MAX)
}

impl BrowserEngine for MockEngine {
    fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    fn set_adblocker(&mut self, adblocker: Arc<AdBlocker>) {
        self.adblocker = Some(adblocker);
    }

    fn attach_tab(&mut self, tab: TabId, _view: &NativeView) {
        self.tabs.entry(tab).or_default();
    }

    fn send(&mut self, cmd: EngineCommand) {
        self.commands.push(cmd.clone());
        match cmd {
            EngineCommand::Navigate { tab, url } => {
                let title = title_for(&url);
                {
                    let state = self.tab_mut(tab);
                    if !state.url.is_empty() && state.url != url {
                        state.history.truncate(state.index + 1);
                        state.history.push(url.clone());
                        state.index = state.history.len() - 1;
                    } else if state.history.is_empty() {
                        state.history.push(url.clone());
                        state.index = 0;
                    }
                    state.url = url.clone();
                    state.title = title.clone();
                    state.loading = false;
                    state.can_back = state.index > 0;
                    state.can_forward = state.index + 1 < state.history.len();
                }
                self.push(EngineEvent::LoadingChanged { tab, loading: true });
                self.push(EngineEvent::ProgressChanged { tab, progress: 0.4 });
                self.push(EngineEvent::UrlChanged {
                    tab,
                    url: url.clone(),
                });
                self.push(EngineEvent::TitleChanged { tab, title });
                let (can_back, can_forward) = {
                    let state = self.tab_mut(tab);
                    (state.can_back, state.can_forward)
                };
                self.push(EngineEvent::HistoryChanged {
                    tab,
                    can_back,
                    can_forward,
                });
                self.push(EngineEvent::ProgressChanged { tab, progress: 1.0 });
                self.push(EngineEvent::LoadingChanged {
                    tab,
                    loading: false,
                });

                if let Some(blocker) = &self.adblocker {
                    let probe = "https://securepubads.g.doubleclick.net/tag/js/gpt.js";
                    if blocker
                        .check_request(probe, &url, "script", &adblock::host_of(&url))
                        .is_block()
                    {
                        self.push(EngineEvent::AdBlocked {
                            tab,
                            url: probe.into(),
                            count: 1,
                        });
                    }
                }
            }
            EngineCommand::Back { tab } => {
                let url = {
                    let state = self.tab_mut(tab);
                    if state.index == 0 {
                        return;
                    }
                    state.index -= 1;
                    state.url = state.history[state.index].clone();
                    state.can_back = state.index > 0;
                    state.can_forward = true;
                    state.url.clone()
                };
                self.push(EngineEvent::UrlChanged { tab, url });
            }
            EngineCommand::Forward { tab } => {
                let url = {
                    let state = self.tab_mut(tab);
                    if state.index + 1 >= state.history.len() {
                        return;
                    }
                    state.index += 1;
                    state.url = state.history[state.index].clone();
                    state.can_back = true;
                    state.can_forward = state.index + 1 < state.history.len();
                    state.url.clone()
                };
                self.push(EngineEvent::UrlChanged { tab, url });
            }
            EngineCommand::Reload { tab } => {
                self.push(EngineEvent::LoadingChanged { tab, loading: true });
                self.push(EngineEvent::LoadingChanged {
                    tab,
                    loading: false,
                });
            }
            EngineCommand::Stop { tab } => {
                self.tab_mut(tab).loading = false;
                self.push(EngineEvent::LoadingChanged {
                    tab,
                    loading: false,
                });
            }
            EngineCommand::CloseTab { tab } => {
                self.tabs.remove(&tab);
                if self.focused == Some(tab) {
                    self.focused = None;
                }
            }
            EngineCommand::FocusTab { tab } => {
                self.focused = Some(tab);
                for (id, state) in &mut self.tabs {
                    state.visible = *id == tab;
                }
            }
            EngineCommand::SetVisible { tab, visible } => {
                self.tab_mut(tab).visible = visible;
            }
            EngineCommand::ExecuteScript { tab, script } => {
                self.executed_scripts.push((tab, script));
            }
            EngineCommand::SetContextMenuItems { tab, items } => {
                self.context_menus.insert(tab, items);
            }
            EngineCommand::FindStart { tab, query } => {
                self.start_find(tab, query);
            }
            EngineCommand::FindNext { tab } => {
                self.step_find(tab, 1);
            }
            EngineCommand::FindPrevious { tab } => {
                self.step_find(tab, -1);
            }
            EngineCommand::FindStop { tab } => {
                self.stop_find(tab);
            }
            EngineCommand::Print { tab } => {
                self.tab_mut(tab);
                self.prints_requested = self.prints_requested.saturating_add(1);
            }
            EngineCommand::PauseDownload { id } => {
                self.control_download(id, DownloadStatus::Paused);
            }
            EngineCommand::ResumeDownload { id } => {
                self.control_download(id, DownloadStatus::InProgress);
            }
            EngineCommand::CancelDownload { id } => {
                self.control_download(id, DownloadStatus::Interrupted);
            }
        }
    }

    fn poll(&mut self) {}

    fn drain_events(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.events)
    }

    fn executed_scripts(&self) -> &[(TabId, String)] {
        &self.executed_scripts
    }

    fn context_menu_items(&self, tab: TabId) -> &[ContextMenuEntry] {
        self.context_menus
            .get(&tab)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn set_zoom_factor(&mut self, factor: f64) {
        self.zoom_factor = factor;
    }

    fn set_font_size_percent(&mut self, percent: u16) {
        self.font_size_percent = percent;
    }

    fn set_https_only(&mut self, enabled: bool) {
        self.https_only = enabled;
    }

    fn set_block_popups(&mut self, enabled: bool) {
        self.block_popups = enabled;
    }

    fn set_download_dir(&mut self, dir: Option<PathBuf>) {
        self.download_dir = dir;
    }

    fn set_ask_download_save_as(&mut self, enabled: bool) {
        self.ask_download_save_as = enabled;
    }

    fn set_tracking_prevention_level(&mut self, level: TrackingPreventionLevel) {
        self.tracking_prevention_level = level;
    }

    fn clear_cookies(&mut self) {
        self.cookies_cleared = self.cookies_cleared.saturating_add(1);
    }

    fn clear_browsing_data(&mut self) {
        self.browsing_data_cleared = self.browsing_data_cleared.saturating_add(1);
        self.cookies_cleared = self.cookies_cleared.saturating_add(1);
    }

    fn zoom_factor(&self) -> f64 {
        self.zoom_factor
    }

    fn font_size_percent(&self) -> u16 {
        self.font_size_percent
    }

    fn https_only(&self) -> bool {
        self.https_only
    }

    fn block_popups(&self) -> bool {
        self.block_popups
    }

    fn download_dir(&self) -> Option<PathBuf> {
        self.download_dir.clone()
    }

    fn ask_download_save_as(&self) -> bool {
        self.ask_download_save_as
    }

    fn tracking_prevention_level(&self) -> TrackingPreventionLevel {
        self.tracking_prevention_level
    }

    fn cookies_cleared(&self) -> u32 {
        self.cookies_cleared
    }

    fn browsing_data_cleared(&self) -> u32 {
        self.browsing_data_cleared
    }

    fn prints_requested(&self) -> u32 {
        self.prints_requested
    }

    fn inject_download(
        &mut self,
        tab: TabId,
        url: String,
        path: String,
        status: DownloadStatus,
    ) -> u64 {
        MockEngine::inject_download(self, tab, url, path, status)
    }

    fn download_controls_requested(&self) -> u32 {
        self.download_controls_requested
    }
}

fn title_for(url: &str) -> String {
    if url.is_empty() || url == "about:blank" {
        "New tab".into()
    } else {
        adblock::host_of(url)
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
    use crate::BrowserEngine;

    #[test]
    fn navigate_emits_url_and_title() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        engine.send(EngineCommand::Navigate {
            tab,
            url: "https://example.com/watch".into(),
        });
        let events = engine.drain_events();
        assert!(events.iter().any(|e| matches!(e, EngineEvent::UrlChanged { url, .. } if url == "https://example.com/watch")));
        assert!(events.iter().any(
            |e| matches!(e, EngineEvent::TitleChanged { title, .. } if title == "example.com")
        ));
    }

    #[test]
    fn execute_script_records_and_web_message_roundtrips() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        engine.send(EngineCommand::ExecuteScript {
            tab,
            script: "window.__rune = 1".into(),
        });
        assert_eq!(
            engine.executed_scripts,
            vec![(tab, "window.__rune = 1".into())]
        );
        engine.inject_web_message(tab, r#"{"ok":true}"#);
        let events = engine.drain_events();
        assert!(events.iter().any(|e| matches!(
            e,
            EngineEvent::WebMessage { tab: id, json } if *id == tab && json == r#"{"ok":true}"#
        )));
    }

    #[test]
    fn context_menu_items_record_and_selection_roundtrips() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        let entry = ContextMenuEntry {
            id: "ext-1\x1fMark page".into(),
            label: "Mark page".into(),
        };
        engine.send(EngineCommand::SetContextMenuItems {
            tab,
            items: vec![entry.clone()],
        });
        assert_eq!(engine.context_menu_items(tab), [entry]);
        assert!(engine.context_menu_items(TabId(2)).is_empty());

        engine.inject_context_menu_selection(tab, "ext-1\x1fMark page");
        let events = engine.drain_events();
        assert!(events.iter().any(|e| matches!(
            e,
            EngineEvent::ContextMenuItemSelected { tab: id, id: selected }
                if *id == tab && selected == "ext-1\u{1f}Mark page"
        )));

        engine.send(EngineCommand::SetContextMenuItems {
            tab,
            items: Vec::new(),
        });
        assert!(engine.context_menu_items(tab).is_empty());
    }

    #[test]
    fn settings_setters_record_values() {
        let mut engine = MockEngine::new();
        engine.set_zoom_factor(1.25);
        engine.set_font_size_percent(110);
        engine.set_https_only(true);
        engine.set_block_popups(true);
        engine.set_download_dir(Some(PathBuf::from(r"C:\Downloads")));
        engine.set_ask_download_save_as(true);
        engine.set_tracking_prevention_level(TrackingPreventionLevel::Strict);
        assert_eq!(engine.zoom_factor(), 1.25);
        assert_eq!(engine.font_size_percent(), 110);
        assert!(engine.https_only());
        assert!(engine.block_popups());
        assert_eq!(engine.download_dir(), Some(PathBuf::from(r"C:\Downloads")));
        assert!(engine.ask_download_save_as());
        assert_eq!(
            engine.tracking_prevention_level(),
            TrackingPreventionLevel::Strict
        );
        engine.set_download_dir(None);
        engine.set_ask_download_save_as(false);
        engine.set_tracking_prevention_level(TrackingPreventionLevel::Balanced);
        assert!(engine.download_dir().is_none());
        assert!(!engine.ask_download_save_as());
        assert_eq!(
            engine.tracking_prevention_level(),
            TrackingPreventionLevel::Balanced
        );
        engine.clear_cookies();
        engine.clear_browsing_data();
        assert_eq!(engine.cookies_cleared(), 2);
        assert_eq!(engine.browsing_data_cleared(), 1);
    }

    #[test]
    fn find_start_next_previous_and_stop() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        engine.send(EngineCommand::Navigate {
            tab,
            url: "https://example.com/watch".into(),
        });
        let _ = engine.drain_events();
        engine.send(EngineCommand::FindStart {
            tab,
            query: "example".into(),
        });
        let started = engine.drain_events();
        assert!(started.iter().any(|event| matches!(
            event,
            EngineEvent::FindResult {
                match_count,
                active_index,
                ..
            } if *match_count >= 1 && *active_index == 1
        )));
        engine.send(EngineCommand::FindNext { tab });
        let next = engine.drain_events();
        assert!(next.iter().any(|event| matches!(
            event,
            EngineEvent::FindResult { active_index, .. } if *active_index >= 1
        )));
        engine.send(EngineCommand::FindPrevious { tab });
        let prev = engine.drain_events();
        assert!(prev.iter().any(|event| matches!(
            event,
            EngineEvent::FindResult { active_index, .. } if *active_index >= 1
        )));
        engine.send(EngineCommand::FindStop { tab });
        let stopped = engine.drain_events();
        assert!(stopped.iter().any(|event| matches!(
            event,
            EngineEvent::FindResult {
                match_count: 0,
                active_index: -1,
                ..
            }
        )));
        engine.send(EngineCommand::FindStart {
            tab,
            query: "   ".into(),
        });
        let empty = engine.drain_events();
        assert!(empty.iter().any(|event| matches!(
            event,
            EngineEvent::FindResult {
                match_count: 0,
                active_index: -1,
                ..
            }
        )));
    }

    #[test]
    fn print_records_the_request() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        engine.send(EngineCommand::Navigate {
            tab,
            url: "https://example.com/watch".into(),
        });
        engine.send(EngineCommand::Print { tab });
        assert_eq!(engine.prints_requested(), 1);
        engine.send(EngineCommand::Print { tab });
        assert_eq!(engine.prints_requested(), 2);
    }

    #[test]
    fn inject_download_emits_updates() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        let id = engine.inject_download(
            tab,
            "https://example.com/report.pdf",
            r"C:\Downloads\report.pdf",
            DownloadStatus::InProgress,
        );
        engine.inject_download_update(
            id,
            tab,
            "https://example.com/report.pdf",
            r"C:\Downloads\report.pdf",
            DownloadStatus::Completed,
        );
        let events = engine.drain_events();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            events[0],
            EngineEvent::DownloadUpdated {
                status: DownloadStatus::InProgress,
                ..
            }
        ));
        assert!(matches!(
            events[1],
            EngineEvent::DownloadUpdated {
                status: DownloadStatus::Completed,
                ..
            }
        ));
    }

    #[test]
    fn pause_resume_and_cancel_tracked_downloads() {
        let mut engine = MockEngine::new();
        let tab = TabId(1);
        let id = engine.inject_download(
            tab,
            "https://example.com/big.bin",
            r"C:\Downloads\big.bin",
            DownloadStatus::InProgress,
        );
        let _ = engine.drain_events();

        engine.send(EngineCommand::PauseDownload { id });
        let paused = engine.drain_events();
        assert_eq!(engine.download_controls_requested(), 1);
        assert!(matches!(
            paused.as_slice(),
            [EngineEvent::DownloadUpdated {
                status: DownloadStatus::Paused,
                ..
            }]
        ));

        engine.send(EngineCommand::ResumeDownload { id });
        let resumed = engine.drain_events();
        assert_eq!(engine.download_controls_requested(), 2);
        assert!(matches!(
            resumed.as_slice(),
            [EngineEvent::DownloadUpdated {
                status: DownloadStatus::InProgress,
                ..
            }]
        ));

        engine.send(EngineCommand::CancelDownload { id });
        let cancelled = engine.drain_events();
        assert_eq!(engine.download_controls_requested(), 3);
        assert!(matches!(
            cancelled.as_slice(),
            [EngineEvent::DownloadUpdated {
                status: DownloadStatus::Interrupted,
                ..
            }]
        ));

        engine.send(EngineCommand::PauseDownload { id: 99 });
        assert!(engine.drain_events().is_empty());
        assert_eq!(engine.download_controls_requested(), 4);
    }
}
