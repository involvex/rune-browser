//! In-memory engine for headless UI tests and non-Windows fallbacks.

use std::collections::HashMap;
use std::sync::Arc;

use adblock::AdBlocker;
use rune::{NativeView, Waker};

use crate::{BrowserEngine, EngineCommand, EngineEvent, TabId};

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
}

/// Records commands and synthesizes navigation events without a real webview.
pub struct MockEngine {
    tabs: HashMap<TabId, MockTab>,
    focused: Option<TabId>,
    events: Vec<EngineEvent>,
    waker: Option<Waker>,
    adblocker: Option<Arc<AdBlocker>>,
    pub commands: Vec<EngineCommand>,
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
        }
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
        }
    }

    fn poll(&mut self) {}

    fn drain_events(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.events)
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
}
