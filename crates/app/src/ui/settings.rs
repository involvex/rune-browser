use rune::{TextStyle, col, text};
use rune_kit::{Button, Kit, Switch, TextInput};

use crate::State;

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 620.0).lh(24.0);
const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

pub fn pane(s: &State, k: &Kit) -> rune::El {
    col()
        .key("settings-pane")
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .fill(k.c.layer_01)
        .child(text("Settings").font(FONT_TITLE).color(k.c.text_base))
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
        .child(text("Search engine URL (`{}` is the query)").font(FONT_UI).color(k.c.text_muted))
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
        )
        .child(
            text("Downloads and extra filter lists can plug in here later.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
}
