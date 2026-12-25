use rune::{El, TextStyle, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, TextInput, glyphs};

use crate::State;

const FONT_UI: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

pub fn bar(s: &State, k: &Kit) -> El {
    let query = s.find_query.text.as_str();
    let status = find_status(query, s.find_match_count, s.find_active_index);
    row()
        .key("find-bar-row")
        .w_full()
        .h(40.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.bg_deep)
        .child(
            TextInput::new(&s.find_query)
                .placeholder("Find in page")
                .width(None)
                .leading_icon(&glyphs::SEARCH)
                .on_edit(|s: &mut State| &mut s.find_query)
                .on_submit(|s: &mut State, _| s.find_from_query())
                .build(k)
                .key("find-bar")
                .grow(1.0),
        )
        .child(
            text(status)
                .font(FONT_UI)
                .color(k.c.text_muted)
                .key("find-status"),
        )
        .child(
            IconButton::new(&glyphs::CHEVRON_LEFT)
                .variant(IconButtonVariant::Ghost)
                .label("Previous match")
                .help("Previous match")
                .disabled(s.find_match_count <= 0)
                .on_press(|s: &mut State| s.find_previous())
                .build(k)
                .key("find-prev"),
        )
        .child(
            IconButton::new(&glyphs::CHEVRON_RIGHT)
                .variant(IconButtonVariant::Ghost)
                .label("Next match")
                .help("Next match")
                .disabled(s.find_match_count <= 0)
                .on_press(|s: &mut State| s.find_next())
                .build(k)
                .key("find-next"),
        )
        .child(
            IconButton::new(&glyphs::CLOSE)
                .variant(IconButtonVariant::Ghost)
                .label("Close find")
                .help("Close find")
                .on_press(|s: &mut State| s.close_find())
                .build(k)
                .key("find-close"),
        )
}

fn find_status(query: &str, match_count: i32, active_index: i32) -> String {
    if query.trim().is_empty() {
        String::new()
    } else if match_count <= 0 {
        "No matches".into()
    } else if active_index > 0 {
        format!("{active_index}/{match_count}")
    } else {
        format!("{match_count} matches")
    }
}
