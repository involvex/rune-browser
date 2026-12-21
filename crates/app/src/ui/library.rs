use rune::{El, ScrollSpec, TextStyle, col, row, text};
use rune_kit::{Button, IconButton, IconButtonVariant, Kit, ListRow, TextInput, glyphs};

use crate::profile::{format_visited, matches_query, now_ms};
use crate::State;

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
