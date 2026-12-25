use rune::{El, Icon, Spring, TextStyle, el, icon, row, text};
use rune_kit::shell::{TabItem, TabOrientation, TabStrip};
use rune_kit::{Badge, IconButton, IconButtonVariant, Kit, Progress, TextInput, glyphs};

use crate::State;
use crate::ui::icons;
use crate::ui::{RADIUS, TABSTRIP_H, TITLEBAR_H, TOOLBAR_H};

const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);
const FONT_MD: TextStyle = TextStyle::new(13.0, 600.0).lh(18.0);
const SPRING: Spring = Spring::new(0.28, 0.0);

pub fn titlebar_h() -> f32 {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        TITLEBAR_H
    } else {
        0.0
    }
}

pub fn titlebar(k: &Kit, title: &str, caption_leading: f32, caption_trailing: f32) -> El {
    row()
        .key("titlebar")
        .w_full()
        .h(titlebar_h())
        .pl(caption_leading + 12.0)
        .pr(caption_trailing + 4.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .window_drag()
        .child(
            icon(&icons::MARK, 14.0)
                .color(k.c.text_base)
                .key("brand-mark"),
        )
        .child(text(title).font(FONT_UI).color(k.c.text_base))
        .child(el().grow(1.0))
}

pub fn tab_strip(s: &State, k: &Kit, viewport: Option<f32>) -> El {
    let active = s.active_tab().map(|t| t.id.to_string());
    let tabs = s.tabs.iter().map(|tab| {
        let title = if tab.title.is_empty() {
            "New tab".to_string()
        } else {
            tab.title.clone()
        };
        TabItem::<State>::new(tab.id.to_string(), title)
    });
    let plus = IconButton::new(&glyphs::PLUS)
        .variant(IconButtonVariant::Ghost)
        .label("New tab")
        .help("New tab")
        .on_press(|s: &mut State| s.open_new_tab())
        .build(k)
        .key("new-tab");
    let mut strip = TabStrip::<State>::new("tabs", TabOrientation::Horizontal)
        .tabs(tabs)
        .row_height(TABSTRIP_H)
        .fill(k.c.bg_deep)
        .trailing_action(plus)
        .on_select(|s: &mut State, id, _| {
            if let Ok(id) = id.parse::<u64>() {
                s.select_tab(id);
            }
        })
        .on_close(|s: &mut State, id, _| {
            if let Ok(id) = id.parse::<u64>() {
                s.close_tab(id);
            }
        });
    if let Some(id) = active.as_deref() {
        strip = strip.active(Some(id));
    }
    if let Some(width) = viewport {
        strip = strip.viewport_width(Some(width));
    }
    el().key("tab-strip")
        .w_full()
        .h(TABSTRIP_H)
        .fill(k.c.bg_deep)
        .child(strip.build(k))
}

pub fn toolbar(s: &State, k: &Kit) -> El {
    let tab = s.active_tab();
    let can_back = tab.map(|t| t.can_back).unwrap_or(false);
    let can_forward = tab.map(|t| t.can_forward).unwrap_or(false);
    let loading = tab.map(|t| t.loading).unwrap_or(false);
    let blocked = tab.map(|t| t.blocked_count).unwrap_or(0);
    let address = tab.map(|t| &t.address);
    let bookmarked = s.active_bookmarked();
    let can_bookmark = s
        .active_tab()
        .is_some_and(|t| crate::profile::is_recordable_url(&t.url));
    let reload_icon = if loading {
        &glyphs::CLOSE
    } else {
        &icons::RELOAD
    };
    let address_text = address.map(|edit| edit.text.as_str()).unwrap_or("");
    let address_el = if let Some(edit) = address {
        TextInput::new(edit)
            .placeholder("Search or enter address")
            .width(None)
            .leading_icon(address_glyph(address_text))
            .on_edit_opt(|s: &mut State| s.active_tab_mut().map(|t| &mut t.address))
            .on_submit(|s: &mut State, _| s.go())
            .build(k)
            .key("address-bar")
            .grow(1.0)
    } else {
        el().grow(1.0).key("address-bar")
    };

    let mut shield = row().gap(2.0).center_y().child(
        IconButton::new(&icons::SHIELD)
            .variant(IconButtonVariant::Ghost)
            .label("Ad blocking")
            .help("Ad blocking")
            .pressed(s.shield_open)
            .on_press(|s: &mut State| s.toggle_shield())
            .build(k)
            .key("shield-button"),
    );
    if blocked > 0 {
        shield = shield.child(Badge::new(blocked.to_string()).build(k).key("shield-count"));
    }

    let nav = row()
        .gap(2.0)
        .center_y()
        .child(nav_button(
            k,
            &glyphs::CHEVRON_LEFT,
            "Back",
            "nav-back",
            !can_back,
            |s| s.go_back(),
        ))
        .child(nav_button(
            k,
            &glyphs::CHEVRON_RIGHT,
            "Forward",
            "nav-forward",
            !can_forward,
            |s| s.go_forward(),
        ))
        .child(nav_button(
            k,
            reload_icon,
            if loading { "Stop" } else { "Reload" },
            "nav-reload",
            false,
            |s| s.reload_or_stop(),
        ));

    let library = row()
        .gap(2.0)
        .center_y()
        .child(shield)
        .child(
            IconButton::new(&glyphs::CLOCK)
                .variant(IconButtonVariant::Ghost)
                .label("History")
                .help("History")
                .pressed(s.pane == crate::SidebarPane::History)
                .on_press(|s: &mut State| s.toggle_pane(crate::SidebarPane::History))
                .build(k)
                .key("history-button"),
        )
        .child(
            IconButton::new(&icons::RIBBON)
                .variant(IconButtonVariant::Ghost)
                .label("Bookmarks")
                .help("Bookmarks")
                .pressed(s.pane == crate::SidebarPane::Bookmarks)
                .on_press(|s: &mut State| s.toggle_pane(crate::SidebarPane::Bookmarks))
                .build(k)
                .key("bookmarks-button"),
        )
        .child(
            IconButton::new(&icons::DOWNLOAD)
                .variant(IconButtonVariant::Ghost)
                .label("Downloads")
                .help("Downloads")
                .pressed(s.pane == crate::SidebarPane::Downloads)
                .on_press(|s: &mut State| s.toggle_pane(crate::SidebarPane::Downloads))
                .build(k)
                .key("downloads-button"),
        )
        .child(
            IconButton::new(&icons::GEAR)
                .variant(IconButtonVariant::Ghost)
                .label("Settings")
                .help("Settings")
                .pressed(s.pane == crate::SidebarPane::Settings)
                .on_press(|s: &mut State| s.toggle_pane(crate::SidebarPane::Settings))
                .build(k)
                .key("settings-button"),
        );

    let enabled = s.enabled_extension_count();
    let mut extensions = row().gap(2.0).center_y().child(
        IconButton::new(&icons::PUZZLE)
            .variant(IconButtonVariant::Ghost)
            .label("Extensions")
            .help("Extensions")
            .pressed(s.extensions_open)
            .on_press(|s: &mut State| s.toggle_extensions_popup())
            .build(k)
            .key("extensions-button"),
    );
    if enabled > 0 {
        extensions = extensions.child(
            Badge::new(enabled.to_string())
                .build(k)
                .key("extensions-count"),
        );
    }
    let library = library.child(extensions);

    row()
        .key("toolbar")
        .w_full()
        .h(TOOLBAR_H)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(nav)
        .child(address_el)
        .child(
            IconButton::new(&glyphs::SEARCH)
                .variant(IconButtonVariant::Ghost)
                .label("Find in page")
                .help("Find in page")
                .pressed(s.find_open)
                .on_press(|s: &mut State| s.toggle_find())
                .build(k)
                .key("find-button"),
        )
        .child(
            IconButton::new(if bookmarked {
                &glyphs::STAR_FILLED
            } else {
                &glyphs::STAR
            })
            .variant(IconButtonVariant::Ghost)
            .label(if bookmarked {
                "Remove bookmark"
            } else {
                "Bookmark this page"
            })
            .help("Bookmark this page")
            .pressed(bookmarked)
            .disabled(!can_bookmark)
            .on_press(|s: &mut State| s.toggle_bookmark())
            .build(k)
            .key("bookmark-button"),
        )
        .child(
            el().w(1.0)
                .h(18.0)
                .fill(k.c.border_muted)
                .key("toolbar-divider"),
        )
        .child(library)
}

fn address_glyph(address: &str) -> &'static Icon {
    let trimmed = address.trim();
    if trimmed.starts_with("https://") {
        &glyphs::LOCK
    } else if trimmed.starts_with("http://") {
        &glyphs::WARNING
    } else {
        &glyphs::SEARCH
    }
}

fn nav_button(
    k: &Kit,
    glyph: &'static Icon,
    label: &'static str,
    key: &'static str,
    disabled: bool,
    press: impl Fn(&mut State) + Clone + 'static,
) -> El {
    IconButton::new(glyph)
        .variant(IconButtonVariant::Ghost)
        .label(label)
        .disabled(disabled)
        .on_press(press)
        .build(k)
        .key(key)
}

pub fn progress_hairline(s: &State, k: &Kit) -> El {
    let loading = s.active_tab().map(|t| t.loading).unwrap_or(false);
    let progress = s.active_tab().map(|t| t.progress).unwrap_or(0.0);
    if !loading {
        return el().w_full().h(1.0).fill(k.c.border_muted).key("progress");
    }
    Progress::new(Some(progress))
        .height(2.0)
        .build(k)
        .key("progress")
        .w_full()
}

pub fn error_banner(message: &str, k: &Kit) -> El {
    row()
        .key("engine-error")
        .w_full()
        .px(12.0)
        .py(8.0)
        .fill(k.c.layer_01)
        .child(text(message).font(FONT_MD).color(k.c.text_base))
}

pub fn content(s: &State, k: &Kit) -> El {
    match s.pane {
        crate::SidebarPane::Settings => crate::ui::settings::pane(s, k),
        crate::SidebarPane::History => crate::ui::library::history_pane(s, k),
        crate::SidebarPane::Bookmarks => crate::ui::library::bookmarks_pane(s, k),
        crate::SidebarPane::Downloads => crate::ui::library::downloads_pane(s, k),
        crate::SidebarPane::None => {
            if s.active_tab().map(|t| t.is_new_tab).unwrap_or(true) {
                crate::ui::new_tab::page(s, k)
            } else if let Some(tab) = s.active_tab() {
                el().key("webview")
                    .w_full()
                    .h_full()
                    .grow(1.0)
                    .radius(RADIUS)
                    .native_view(&tab.view)
                    .motion(SPRING)
            } else {
                crate::ui::new_tab::page(s, k)
            }
        }
    }
}
