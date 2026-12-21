use rune::{El, ScrollSpec, TextStyle, col, row, text};
use rune_kit::{
    Button, IconButton, IconButtonVariant, Kit, ListRow, SegmentedControl, Switch, TextInput,
    glyphs,
};

use crate::State;
use crate::profile::{format_visited, now_ms};

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 620.0).lh(24.0);
const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

pub fn pane(s: &State, k: &Kit) -> El {
    let mut lists = col().key("settings-filter-list").w_full().gap(6.0);
    for (index, list) in s.filter_lists.iter().enumerate() {
        let id = list.id.clone();
        let toggle_id = list.id.clone();
        let mut description = list.url.clone();
        if let Some(err) = s.filter_list_error_for(&list.id) {
            description = format!("{description} · {err}");
        } else if let Some(updated) = s.filter_list_updated_ms(&list.id) {
            description = format!(
                "{description} · updated {}",
                format_visited(updated, now_ms())
            );
        } else if s.filter_cache_ready() {
            description = format!("{description} · not downloaded yet");
        }
        let mut row_item = ListRow::new(list.title.clone())
            .key(format!("settings-filter-{index}"))
            .description(description)
            .leading(
                Switch::new(list.enabled)
                    .on_toggle(move |s: &mut State| s.toggle_filter_list(&toggle_id))
                    .build(k)
                    .key(format!("settings-filter-toggle-{index}")),
            );
        if !list.builtin {
            row_item = row_item.trailing(
                IconButton::new(&glyphs::CLOSE)
                    .variant(IconButtonVariant::Ghost)
                    .label("Remove list")
                    .on_press(move |s: &mut State| s.remove_filter_list(&id))
                    .build(k)
                    .key(format!("settings-filter-remove-{index}")),
            );
        }
        lists = lists.child(row_item.build(k));
    }

    let status = if s.filter_status.is_empty() {
        "EasyList and EasyPrivacy refresh in the background.".to_string()
    } else {
        s.filter_status.clone()
    };

    let body = col()
        .key("settings-body")
        .w_full()
        .gap(14.0)
        .child(text("Settings").font(FONT_TITLE).color(k.c.text_base))
        .child(text("Appearance").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(&["System", "Light", "Dark"], Some(s.settings.theme.index()))
                .key("settings-theme")
                .label("Theme")
                .fit()
                .on_pick(|s: &mut State, index, _| {
                    s.set_theme(crate::profile::ThemeChoice::from_index(index));
                })
                .build(k),
        )
        .child(
            Switch::new(s.settings.adblock_enabled)
                .label("Block ads and trackers")
                .on_toggle(|s: &mut State| {
                    let next = !s.settings.adblock_enabled;
                    s.set_adblock_enabled(next);
                })
                .build(k)
                .key("settings-adblock"),
        )
        .child(
            Switch::new(s.settings.block_cosmetic)
                .label("Hide cosmetic ads")
                .on_toggle(|s: &mut State| {
                    let next = !s.settings.block_cosmetic;
                    s.set_cosmetic_enabled(next);
                })
                .build(k)
                .key("settings-cosmetic"),
        )
        .child(
            text("Search engine URL (`{}` is the query)")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.settings.search_engine_url)
                .width(None)
                .on_edit(|s: &mut State| &mut s.settings.search_engine_url)
                .build(k)
                .key("settings-search"),
        )
        .child(text("Homepage").font(FONT_UI).color(k.c.text_muted))
        .child(
            TextInput::new(&s.settings.homepage)
                .width(None)
                .on_edit(|s: &mut State| &mut s.settings.homepage)
                .build(k)
                .key("settings-home"),
        )
        .child(text("Filter lists").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text(status)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-filter-status"),
        )
        .child(
            Button::new(if s.filter_refreshing {
                "Refreshing…"
            } else {
                "Refresh lists"
            })
            .disabled(s.filter_refreshing)
            .on_press(|s: &mut State| s.refresh_filter_lists())
            .build(k)
            .key("settings-filter-refresh"),
        )
        .child(lists)
        .child(
            text("Add a custom list URL")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.filter_list_draft)
                .width(None)
                .placeholder("https://example.com/list.txt")
                .on_edit(|s: &mut State| &mut s.filter_list_draft)
                .on_submit(|s: &mut State, _| s.add_filter_list_from_draft())
                .build(k)
                .key("settings-filter-url"),
        )
        .child(
            Button::new("Add list")
                .on_press(|s: &mut State| s.add_filter_list_from_draft())
                .build(k)
                .key("settings-filter-add"),
        )
        .child({
            let error = s.filter_list_error.clone().unwrap_or_default();
            text(error)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-filter-error")
        })
        .child(
            row()
                .gap(8.0)
                .child(
                    Button::new("History")
                        .on_press(|s: &mut State| s.pane = crate::SidebarPane::History)
                        .build(k)
                        .key("settings-history"),
                )
                .child(
                    Button::new("Bookmarks")
                        .on_press(|s: &mut State| s.pane = crate::SidebarPane::Bookmarks)
                        .build(k)
                        .key("settings-bookmarks"),
                )
                .child(
                    Button::new("Back to browsing")
                        .on_press(|s: &mut State| s.pane = crate::SidebarPane::None)
                        .build(k)
                        .key("settings-close"),
                ),
        );

    let scroller = col()
        .key("settings-scroll")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body);

    col()
        .key("settings-pane")
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .fill(k.c.layer_01)
        .child(k.scroll_bar(scroller))
}
