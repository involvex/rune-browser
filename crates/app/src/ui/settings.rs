use rune::{El, ScrollSpec, TextStyle, col, row, text};
use rune_kit::{
    Button, ButtonVariant, IconButton, IconButtonVariant, Kit, ListRow, SegmentedControl, Switch,
    TextInput, glyphs,
};

use crate::profile::{format_visited, now_ms};
use crate::{SettingsAction, SettingsSection, State};

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 620.0).lh(24.0);
const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

const SECTIONS: &[(&str, &str, SettingsSection)] = &[
    ("settings-nav-general", "General", SettingsSection::General),
    (
        "settings-nav-appearance",
        "Appearance",
        SettingsSection::Appearance,
    ),
    ("settings-nav-privacy", "Privacy", SettingsSection::Privacy),
    ("settings-nav-data", "Data", SettingsSection::Data),
    (
        "settings-nav-advanced",
        "Advanced",
        SettingsSection::Advanced,
    ),
    (
        "settings-nav-extensions",
        "Extensions",
        SettingsSection::Extensions,
    ),
];

pub fn pane(s: &State, k: &Kit) -> El {
    let mut nav = row().key("settings-nav").w_full().gap(6.0);
    for (key, label, section) in SECTIONS {
        let selected = s.settings_section == *section;
        let section = *section;
        nav = nav.child(
            Button::new(*label)
                .variant(if selected {
                    ButtonVariant::Neutral
                } else {
                    ButtonVariant::Ghost
                })
                .pressed(selected)
                .on_press(move |s: &mut State| s.set_settings_section(section))
                .build(k)
                .key(*key),
        );
    }

    let mut body = col()
        .key("settings-body")
        .w_full()
        .gap(14.0)
        .child(text("Settings").font(FONT_TITLE).color(k.c.text_base))
        .child(nav);

    body = body.child(match s.settings_section {
        SettingsSection::General => general_section(s, k),
        SettingsSection::Appearance => appearance_section(s, k),
        SettingsSection::Privacy => privacy_section(s, k),
        SettingsSection::Data => data_section(s, k),
        SettingsSection::Advanced => advanced_section(s, k),
        SettingsSection::Extensions => extensions_section(s, k),
    });

    body = body.child(
        row()
            .key("settings-footer")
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

fn section_col(key: &'static str) -> El {
    col().key(key).w_full().gap(14.0)
}

fn general_section(s: &State, k: &Kit) -> El {
    let custom = s.settings.search_preset == crate::SearchEnginePreset::Custom;
    let search_error = s.settings_search_error.clone().unwrap_or_default();
    section_col("settings-section-general")
        .child(text("Homepage").font(FONT_UI).color(k.c.text_muted))
        .child(
            TextInput::new(&s.settings.homepage)
                .width(None)
                .label("Homepage")
                .on_edit(|s: &mut State| &mut s.settings.homepage)
                .build(k)
                .key("settings-home"),
        )
        .child(text("New tab").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(
                &["New tab page", "Homepage"],
                Some(s.settings.new_tab_behavior.index()),
            )
            .key("settings-new-tab")
            .label("New tab")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_new_tab_behavior(crate::NewTabBehavior::from_index(index));
            })
            .build(k),
        )
        .child(text("On startup").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(
                &["Restore tabs", "Homepage"],
                Some(s.settings.startup_behavior.index()),
            )
            .key("settings-startup")
            .label("On startup")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_startup_behavior(crate::StartupBehavior::from_index(index));
            })
            .build(k),
        )
        .child(text("Search engine").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(
                &crate::SearchEnginePreset::LABELS,
                Some(s.settings.search_preset.index()),
            )
            .key("settings-search-preset")
            .label("Search engine")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.apply_search_preset(crate::SearchEnginePreset::from_index(index));
            })
            .build(k),
        )
        .child(
            text("Search engine URL (`{}` is the query)")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.settings.search_engine_url)
                .width(None)
                .label("Search engine URL")
                .read_only(!custom)
                .on_edit(|s: &mut State| &mut s.settings.search_engine_url)
                .on_submit(|s: &mut State, _| s.commit_search_template())
                .build(k)
                .key("settings-search"),
        )
        .child(
            text(search_error)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-search-error"),
        )
        .child(text("Downloads folder").font(FONT_UI).color(k.c.text_muted))
        .child(
            TextInput::new(&s.settings.downloads_dir)
                .width(None)
                .label("Downloads folder")
                .placeholder("Leave empty for the system default")
                .on_edit(|s: &mut State| &mut s.settings.downloads_dir)
                .on_submit(|s: &mut State, _| s.commit_downloads_dir())
                .build(k)
                .key("settings-downloads-dir"),
        )
        .child(
            text("Empty uses the system default download folder. When save-as is off, files save automatically; a repeated name gets a (1) suffix.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            Switch::new(s.settings.ask_download_save_as)
                .label("Ask where to save each file")
                .on_toggle(|s: &mut State| {
                    let next = !s.settings.ask_download_save_as;
                    s.set_ask_download_save_as(next);
                })
                .build(k)
                .key("settings-ask-download-save-as"),
        )
        .child(
            text("Opens a Save dialog for each download. The downloads folder is the starting location when it is set.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(text("Default browser").font(FONT_UI).color(k.c.text_muted))
        .child(
            text("Windows does not let apps set themselves as the default browser. Rune Browser registers as a candidate; pick it in Default apps for HTTP and HTTPS.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-default-browser-help"),
        )
        .child(
            text(s.default_browser_status.summary())
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-default-browser-status"),
        )
        .child(
            Button::new("Open Windows default apps")
                .on_press(|s: &mut State| s.open_default_browser_settings())
                .build(k)
                .key("settings-default-browser"),
        )
        .child({
            let error = s.default_browser_error.clone().unwrap_or_default();
            text(error)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-default-browser-error")
        })
}

fn appearance_section(s: &State, k: &Kit) -> El {
    section_col("settings-section-appearance")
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
        .child(text("Default zoom").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(
                &crate::profile::ZOOM_LABELS,
                Some(crate::profile::zoom_index(s.settings.default_zoom_percent)),
            )
            .key("settings-zoom")
            .label("Default zoom")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_default_zoom(crate::profile::zoom_from_index(index));
            })
            .build(k),
        )
        .child(text("Font size").font(FONT_UI).color(k.c.text_muted))
        .child(
            SegmentedControl::new(
                &crate::FontSizeChoice::LABELS,
                Some(s.settings.font_size.index()),
            )
            .key("settings-font-size")
            .label("Font size")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_font_size(crate::FontSizeChoice::from_index(index));
            })
            .build(k),
        )
}

fn privacy_section(s: &State, k: &Kit) -> El {
    let mut body = section_col("settings-section-privacy")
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
            Switch::new(s.settings.https_only)
                .label("HTTPS-only mode")
                .on_toggle(|s: &mut State| {
                    let next = !s.settings.https_only;
                    s.set_https_only(next);
                })
                .build(k)
                .key("settings-https-only"),
        )
        .child(
            text("Upgrades typed http:// addresses to https://. Local hosts such as localhost stay on HTTP.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            Switch::new(s.settings.block_popups)
                .label("Block pop-ups")
                .on_toggle(|s: &mut State| {
                    let next = !s.settings.block_popups;
                    s.set_block_popups(next);
                })
                .build(k)
                .key("settings-block-popups"),
        )
        .child(
            text("Blocks windows opened without a click. Links with target=_blank still open a tab.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            text("Tracking prevention")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            SegmentedControl::new(
                &crate::TrackingPreventionLevel::LABELS,
                Some(s.settings.tracking_prevention_level.index()),
            )
            .key("settings-tracking-prevention")
            .label("Tracking prevention")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_tracking_prevention_level(crate::TrackingPreventionLevel::from_index(index));
            })
            .build(k),
        )
        .child(
            text("Restricts classified trackers. This is not a third-party-cookie block. Default Balanced matches WebView2.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(text("Paused sites").font(FONT_UI).color(k.c.text_muted));

    if s.settings.paused_hosts.is_empty() {
        body = body.child(
            text("Sites paused from the shield appear here.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-paused-empty"),
        );
    } else {
        let mut list = col().key("settings-paused-list").w_full().gap(6.0);
        for (index, host) in s.settings.paused_hosts.iter().enumerate() {
            let remove_host = host.clone();
            list = list.child(
                ListRow::new(host.clone())
                    .key(format!("settings-paused-{index}"))
                    .description("Ad blocking is paused on this host")
                    .trailing(
                        IconButton::new(&glyphs::CLOSE)
                            .variant(IconButtonVariant::Ghost)
                            .label("Resume blocking")
                            .on_press(move |s: &mut State| s.remove_paused_host(&remove_host))
                            .build(k)
                            .key(format!("settings-paused-remove-{index}")),
                    )
                    .build(k),
            );
        }
        body = body.child(list);
    }
    body
}

fn data_section(s: &State, k: &Kit) -> El {
    let mut body = section_col("settings-section-data");
    let profile_error = s
        .settings_profile_error
        .clone()
        .filter(|error| !error.is_empty());
    if let Some(error) = profile_error {
        body = body.child(
            text(error)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-profile-error"),
        );
    } else {
        let status = s
            .settings_profile_status
            .clone()
            .unwrap_or_else(|| " ".into());
        body = body.child(
            text(status)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-profile-status"),
        );
    }
    body = body
        .child(data_action(
            s,
            k,
            SettingsAction::ClearHistory,
            "settings-clear-history",
            format!("Clear history ({})", s.history.len()),
            "Confirm clear history",
        ))
        .child(data_action(
            s,
            k,
            SettingsAction::ClearBookmarks,
            "settings-clear-bookmarks",
            format!("Clear bookmarks ({})", s.bookmarks.len()),
            "Confirm clear bookmarks",
        ))
        .child(data_action(
            s,
            k,
            SettingsAction::ClearCookies,
            "settings-clear-cookies",
            "Clear cookies".into(),
            "Confirm clear cookies",
        ))
        .child(
            text("Clear cookies deletes first-party and third-party cookies for this profile and signs you out of sites.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-clear-cookies-note"),
        )
        .child(data_action(
            s,
            k,
            SettingsAction::ClearBrowsingData,
            "settings-clear-browsing-data",
            "Clear browsing data".into(),
            "Confirm clear browsing data",
        ))
        .child(
            text("Clear browsing data also removes cache, site storage, download history, and saved form data.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-clear-browsing-data-note"),
        )
        .child(data_action(
            s,
            k,
            SettingsAction::ResetSettings,
            "settings-reset",
            "Reset settings".into(),
            "Confirm reset settings",
        ))
        .child(text("Export profile").font(FONT_UI).color(k.c.text_muted))
        .child(
            TextInput::new(&s.settings_export_path)
                .width(None)
                .label("Export path")
                .placeholder(r"C:\Users\you\rune-profile.json")
                .on_edit(|s: &mut State| &mut s.settings_export_path)
                .on_submit(|s: &mut State, _| s.export_profile_to_path())
                .build(k)
                .key("settings-export-path"),
        )
        .child(
            Button::new("Export profile")
                .on_press(|s: &mut State| s.export_profile_to_path())
                .build(k)
                .key("settings-export"),
        )
        .child(text("Import profile").font(FONT_UI).color(k.c.text_muted))
        .child(
            text("Import replaces settings, history, bookmarks, and extension metadata. Extension files are not copied.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.settings_import_path)
                .width(None)
                .label("Import path")
                .placeholder(r"C:\Users\you\rune-profile.json")
                .on_edit(|s: &mut State| &mut s.settings_import_path)
                .build(k)
                .key("settings-import-path"),
        )
        .child(data_action(
            s,
            k,
            SettingsAction::ImportProfile,
            "settings-import",
            "Import profile".into(),
            "Confirm import profile",
        ));
    body
}

fn data_action(
    s: &State,
    k: &Kit,
    action: SettingsAction,
    key: &'static str,
    label: String,
    confirm_label: &'static str,
) -> El {
    let confirming = s.settings_confirm == Some(action);
    let button = Button::new(if confirming {
        confirm_label
    } else {
        label.as_str()
    })
    .variant(if confirming {
        ButtonVariant::Danger
    } else {
        ButtonVariant::Neutral
    })
    .on_press(move |s: &mut State| s.request_settings_action(action))
    .build(k)
    .key(key);
    if !confirming {
        return button;
    }
    col().w_full().gap(6.0).child(button).child(
        Button::new("Cancel")
            .variant(ButtonVariant::Ghost)
            .on_press(|s: &mut State| s.cancel_settings_action())
            .build(k)
            .key("settings-confirm-cancel"),
    )
}

fn advanced_section(s: &State, k: &Kit) -> El {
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

    section_col("settings-section-advanced")
        .child(text("Filter lists").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text("Auto-refresh interval")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            SegmentedControl::new(
                &crate::FilterRefreshInterval::LABELS,
                Some(s.settings.filter_refresh_interval.index()),
            )
            .key("settings-filter-interval")
            .label("Auto-refresh interval")
            .fit()
            .on_pick(|s: &mut State, index, _| {
                s.set_filter_refresh_interval(crate::FilterRefreshInterval::from_index(index));
            })
            .build(k),
        )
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
                .label("Custom list URL")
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
        .child(text("About").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text(format!(
                "Rune Browser {} · {} {}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ))
            .font(FONT_UI)
            .color(k.c.text_muted)
            .key("settings-about"),
        )
}

fn extensions_section(s: &State, k: &Kit) -> El {
    let mut body = section_col("settings-section-extensions")
        .child(text("Extensions").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text("Content scripts and toolbar actions run in the page. Only install folders you trust. Scripts can read and change matching pages. There is no remote auto-update. Chrome MV2/MV3 folders load content scripts only; background, toolbar actions, and chrome.* APIs are not loaded.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-ext-warning"),
        );

    if s.extensions.is_empty() {
        body = body.child(
            text("No extensions installed.")
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-ext-empty"),
        );
    } else {
        let mut list = col().key("settings-ext-list").w_full().gap(6.0);
        for (index, item) in s.extensions.iter().enumerate() {
            let toggle_id = item.id.clone();
            let remove_id = item.id.clone();
            let reset_id = item.id.clone();
            let perms = if item.permissions.is_empty() {
                "No extra permissions".into()
            } else {
                format!("Permissions: {}", item.permissions.join(", "))
            };
            let state = if item.enabled { "enabled" } else { "disabled" };
            let export_id = item.id.clone();
            let rules = s.extension_rule_summary(item);
            let actions = s.extension_action_summary(item);
            let hash = s.extension_hash_summary(item);
            let source = s.extension_source_summary(item);
            list = list.child(
                ListRow::new(item.name.clone())
                    .key(format!("settings-ext-{index}"))
                    .description(format!(
                        "{} · {} · {state} · {perms} · {rules} · {actions} · {hash} · {source}",
                        item.version, item.install_path
                    ))
                    .leading(
                        Switch::new(item.enabled)
                            .on_toggle(move |s: &mut State| s.toggle_extension(&toggle_id))
                            .build(k)
                            .key(format!("settings-ext-toggle-{index}")),
                    )
                    .trailing(
                        row()
                            .gap(4.0)
                            .child(
                                Button::new("Reset storage")
                                    .variant(ButtonVariant::Ghost)
                                    .on_press(move |s: &mut State| {
                                        s.reset_extension_storage(&reset_id)
                                    })
                                    .build(k)
                                    .key(format!("settings-ext-reset-{index}")),
                            )
                            .child(
                                Button::new("Export .rune-ext.zip")
                                    .variant(ButtonVariant::Ghost)
                                    .on_press(move |s: &mut State| {
                                        s.export_extension(&export_id);
                                    })
                                    .build(k)
                                    .key(format!("settings-ext-export-{index}")),
                            )
                            .child(
                                IconButton::new(&glyphs::CLOSE)
                                    .variant(IconButtonVariant::Ghost)
                                    .label("Remove extension")
                                    .on_press(move |s: &mut State| s.remove_extension(&remove_id))
                                    .build(k)
                                    .key(format!("settings-ext-remove-{index}")),
                            ),
                    )
                    .build(k),
            );
        }
        body = body.child(list);
    }

    body = body
        .child(
            text("Install a Rune folder, a Chrome manifest.json folder, or a .rune-ext.zip")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(
            TextInput::new(&s.extension_draft)
                .width(None)
                .label("Extension folder or zip")
                .placeholder(r"C:\extensions\hello-world.rune-ext.zip")
                .on_edit(|s: &mut State| &mut s.extension_draft)
                .on_submit(|s: &mut State, _| s.install_extension_from_draft())
                .build(k)
                .key("settings-ext-path"),
        )
        .child(
            Button::new(if s.extension_confirm_install {
                "Confirm install"
            } else {
                "Install extension"
            })
            .variant(if s.extension_confirm_install {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Neutral
            })
            .on_press(|s: &mut State| s.install_extension_from_draft())
            .build(k)
            .key("settings-ext-install"),
        );
    if s.extension_confirm_install {
        body = body.child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.cancel_extension_install())
                .build(k)
                .key("settings-ext-cancel"),
        );
    }
    if let Some(message) = s.extension_export_message.clone() {
        body = body.child(
            text(message)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("settings-ext-export-msg"),
        );
    }
    let error = s.extension_error.clone().unwrap_or_default();
    body.child(
        text(error)
            .font(FONT_UI)
            .color(k.c.text_muted)
            .key("settings-ext-error"),
    )
}
