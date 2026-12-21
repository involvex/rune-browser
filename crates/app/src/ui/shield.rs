use rune::{col, text, El};
use rune_kit::{Kit, Link, Popover, Switch};

use crate::State;

const FONT_UI: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).lh(16.0);

pub fn overlay(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let blocked = s.active_tab().map(|t| t.blocked_count).unwrap_or(0);
    let host = s
        .active_tab()
        .map(|t| adblock::host_of(&t.url))
        .unwrap_or_default();
    let paused = s.active_host_paused();
    let status = if s.settings.adblock_enabled {
        format!("{blocked} blocked on this tab")
    } else {
        "Ad blocking is off".into()
    };

    Popover::new("shield")
        .anchor_key("shield-button")
        .title("Shield")
        .open(s.shield_open)
        .on_close(|s: &mut State| s.shield_open = false)
        .child(
            col()
                .key("shield-body")
                .gap(10.0)
                .child(text(status).font(FONT_UI).color(k.c.text_muted))
                .child(
                    Switch::new(s.settings.adblock_enabled)
                        .label("Block ads and trackers")
                        .on_toggle(|s: &mut State| {
                            let next = !s.settings.adblock_enabled;
                            s.set_adblock_enabled(next);
                        })
                        .build(k)
                        .key("shield-enable"),
                )
                .child(
                    Switch::new(paused)
                        .label(if host.is_empty() {
                            "Pause on this site".into()
                        } else {
                            format!("Pause on {host}")
                        })
                        .on_toggle(|s: &mut State| {
                            let next = !s.active_host_paused();
                            s.pause_active_host(next);
                        })
                        .build(k)
                        .key("shield-pause"),
                )
                .child(
                    Link::new("Open settings")
                        .on_press(|s: &mut State| {
                            s.shield_open = false;
                            s.pane = crate::SidebarPane::Settings;
                        })
                        .build(k)
                        .key("shield-settings"),
                ),
        )
        .build_overlay(k, layer);
}
