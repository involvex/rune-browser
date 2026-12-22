use rune::{El, col, text};
use rune_kit::{Kit, Link, Popover, Switch};

use crate::State;

const FONT_UI: rune::TextStyle = rune::TextStyle::new(12.0, 440.0).lh(16.0);

pub fn overlay(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let blocked = s.active_tab().map(|t| t.blocked_count).unwrap_or(0);
    let enabled = s.enabled_extension_count();
    let status = format!("{enabled} enabled · {blocked} blocked on this tab");
    let page_url = s
        .active_tab()
        .map(|tab| tab.url.clone())
        .unwrap_or_default();

    let mut body = col().key("extensions-popup-body").gap(10.0).child(
        text(status)
            .font(FONT_UI)
            .color(k.c.text_muted)
            .key("extensions-popup-status"),
    );

    if s.extensions.is_empty() {
        body = body.child(
            text("No extensions installed.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("extensions-popup-empty"),
        );
    } else {
        for (index, item) in s.extensions.iter().enumerate() {
            let toggle_id = item.id.clone();
            let rules = s.extension_rule_count(item);
            let summary = s.extension_rule_summary(item);
            let mut row = col()
                .key(format!("extensions-popup-row-{index}"))
                .gap(4.0)
                .child(
                    Switch::new(item.enabled)
                        .label(item.name.clone())
                        .on_toggle(move |s: &mut State| s.toggle_extension(&toggle_id))
                        .build(k)
                        .key(format!("extensions-popup-toggle-{index}")),
                )
                .child(
                    text(format!("{rules} rules · {summary}"))
                        .font(FONT_UI)
                        .color(k.c.text_muted)
                        .key(format!("extensions-popup-rules-{index}")),
                );
            if item.enabled {
                for (action_index, action) in
                    s.extension_actions(item, &page_url).into_iter().enumerate()
                {
                    let action_id = item.id.clone();
                    let action_title = action.title.clone();
                    row = row.child(
                        Link::new(action.title)
                            .on_press(move |s: &mut State| {
                                s.run_extension_action(&action_id, &action_title)
                            })
                            .build(k)
                            .key(format!("extensions-popup-action-{index}-{action_index}")),
                    );
                }
            }
            body = body.child(row);
        }
    }

    body = body.child(
        Link::new("Manage extensions")
            .on_press(|s: &mut State| {
                s.extensions_open = false;
                s.pane = crate::SidebarPane::Settings;
                s.set_settings_section(crate::SettingsSection::Extensions);
            })
            .build(k)
            .key("extensions-popup-settings"),
    );

    Popover::new("extensions")
        .anchor_key("extensions-button")
        .title("Extensions")
        .open(s.extensions_open)
        .on_close(|s: &mut State| s.extensions_open = false)
        .child(body)
        .build_overlay(k, layer);
}
