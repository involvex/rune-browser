use rune::{El, ScrollSpec, TextStyle, col, row, text};
use rune_kit::{Button, IconButton, IconButtonVariant, Kit, ListRow, TextInput, glyphs};

use crate::State;
use crate::profile::{DownloadStatus, download_file_name, format_visited, matches_query, now_ms};

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 620.0).lh(24.0);
const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

pub fn history_pane(s: &State, k: &Kit) -> El {
    let query = s.library_query.text.as_str();
    let now = now_ms();
    let mut list = col().key("history-list").w_full().gap(4.0);
    let mut shown = 0usize;
    for (index, entry) in s.history.iter().enumerate().rev() {
        if !matches_query(&entry.title, &entry.url, query) {
            continue;
        }
        let url = entry.url.clone();
        let title = if entry.title.is_empty() {
            entry.url.clone()
        } else {
            entry.title.clone()
        };
        let when = format_visited(entry.visited_at_ms, now);
        list = list.child(
            ListRow::new(title)
                .key(format!("history-row-{index}"))
                .description(format!("{} · {when}", entry.url))
                .on_press(move |s: &mut State| s.open_library_url(url.clone()))
                .build(k),
        );
        shown += 1;
    }
    if shown == 0 {
        list = list.child(
            text(if s.history.is_empty() {
                "Pages you visit will show up here."
            } else {
                "No history matches that filter."
            })
            .font(FONT_UI)
            .color(k.c.text_muted),
        );
    }

    library_shell(
        k,
        "history-pane",
        "History",
        s,
        list,
        Some(
            Button::new("Clear history")
                .on_press(|s: &mut State| s.clear_history())
                .build(k)
                .key("history-clear"),
        ),
    )
}

pub fn bookmarks_pane(s: &State, k: &Kit) -> El {
    let query = s.library_query.text.as_str();
    let mut list = col().key("bookmarks-list").w_full().gap(4.0);
    let mut shown = 0usize;
    for (index, entry) in s.bookmarks.iter().enumerate() {
        if !matches_query(&entry.title, &entry.url, query) {
            continue;
        }
        let open_url = entry.url.clone();
        let remove_url = entry.url.clone();
        let title = if entry.title.is_empty() {
            entry.url.clone()
        } else {
            entry.title.clone()
        };
        list = list.child(
            ListRow::new(title)
                .key(format!("bookmark-row-{index}"))
                .description(entry.url.clone())
                .on_press(move |s: &mut State| s.open_library_url(open_url.clone()))
                .trailing(
                    IconButton::new(&glyphs::CLOSE)
                        .variant(IconButtonVariant::Ghost)
                        .label("Remove bookmark")
                        .on_press(move |s: &mut State| s.remove_bookmark(&remove_url))
                        .build(k)
                        .key(format!("bookmark-remove-{index}")),
                )
                .build(k),
        );
        shown += 1;
    }
    if shown == 0 {
        list = list.child(
            text(if s.bookmarks.is_empty() {
                "Star a page to save it here."
            } else {
                "No bookmarks match that filter."
            })
            .font(FONT_UI)
            .color(k.c.text_muted),
        );
    }

    library_shell(k, "bookmarks-pane", "Bookmarks", s, list, None)
}

pub fn downloads_pane(s: &State, k: &Kit) -> El {
    let query = s.library_query.text.as_str();
    let now = now_ms();
    let mut list = col().key("downloads-list").w_full().gap(4.0);
    let mut shown = 0usize;
    for entry in s.downloads.iter().rev() {
        let name = download_file_name(&entry.path);
        let title = if name == "download" && entry.path.is_empty() {
            if entry.url.is_empty() {
                "Download".to_string()
            } else {
                entry.url.clone()
            }
        } else {
            name
        };
        if !matches_query(&title, &entry.path, query) && !matches_query(&title, &entry.url, query) {
            continue;
        }
        let id = entry.id;
        let can_open = entry.status == DownloadStatus::Completed && !entry.path.is_empty();
        let can_folder = !entry.path.is_empty();
        let can_pause = entry.status == DownloadStatus::InProgress;
        let can_resume = entry.status == DownloadStatus::Paused;
        let can_cancel = can_pause || can_resume;
        let when = if entry.finished_at_ms == 0 {
            entry.status.label().to_string()
        } else {
            format!(
                "{} · {}",
                entry.status.label(),
                format_visited(entry.finished_at_ms, now)
            )
        };
        let description = if entry.path.is_empty() {
            format!("{when} · {}", entry.url)
        } else {
            format!("{when} · {}", entry.path)
        };
        let mut actions = row().gap(2.0).center_y();
        if can_open {
            actions = actions.child(
                Button::new("Open")
                    .on_press(move |s: &mut State| s.open_download_file(id))
                    .build(k)
                    .key(format!("download-open-{id}")),
            );
        }
        if can_folder {
            actions = actions.child(
                Button::new("Folder")
                    .on_press(move |s: &mut State| s.open_download_folder(id))
                    .build(k)
                    .key(format!("download-folder-{id}")),
            );
        }
        if can_pause {
            actions = actions.child(
                Button::new("Pause")
                    .on_press(move |s: &mut State| s.pause_download(id))
                    .build(k)
                    .key(format!("download-pause-{id}")),
            );
        }
        if can_resume {
            actions = actions.child(
                Button::new("Resume")
                    .on_press(move |s: &mut State| s.resume_download(id))
                    .build(k)
                    .key(format!("download-resume-{id}")),
            );
        }
        if can_cancel {
            actions = actions.child(
                Button::new("Cancel")
                    .on_press(move |s: &mut State| s.cancel_download(id))
                    .build(k)
                    .key(format!("download-cancel-{id}")),
            );
        }
        list = list.child(
            ListRow::new(title)
                .key(format!("download-row-{id}"))
                .description(description)
                .trailing(actions)
                .build(k),
        );
        shown += 1;
    }
    if shown == 0 {
        list = list.child(
            text(if s.downloads.is_empty() {
                "Files you download will show up here."
            } else {
                "No downloads match that filter."
            })
            .font(FONT_UI)
            .color(k.c.text_muted),
        );
    }

    library_shell(
        k,
        "downloads-pane",
        "Downloads",
        s,
        list,
        Some(
            Button::new("Clear downloads")
                .on_press(|s: &mut State| s.clear_downloads())
                .build(k)
                .key("downloads-clear"),
        ),
    )
}

fn library_shell(
    k: &Kit,
    key: &'static str,
    title: &'static str,
    s: &State,
    list: El,
    extra: Option<El>,
) -> El {
    let mut header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(title).font(FONT_TITLE).color(k.c.text_base).grow(1.0))
        .child(
            Button::new("Back to browsing")
                .on_press(|s: &mut State| s.pane = crate::SidebarPane::None)
                .build(k)
                .key("library-close"),
        );
    if let Some(extra) = extra {
        header = header.child(extra);
    }

    let scroller = col()
        .key("library-scroll")
        .w_full()
        .grow(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(list);

    col()
        .key(key)
        .w_full()
        .h_full()
        .padding(24.0)
        .gap(14.0)
        .fill(k.c.layer_01)
        .child(header)
        .child(
            TextInput::new(&s.library_query)
                .width(None)
                .placeholder("Filter")
                .on_edit(|s: &mut State| &mut s.library_query)
                .build(k)
                .key("library-filter"),
        )
        .child(k.scroll_bar(scroller))
}
