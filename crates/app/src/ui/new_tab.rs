use rune::{El, Icon, TextStyle, col, icon, row, text};
use rune_kit::{Kit, glyphs};

use crate::State;
use crate::ui::icons;

const FONT_TITLE: TextStyle = TextStyle::new(22.0, 620.0).lh(28.0).tracking(-0.2);
const FONT_UI: TextStyle = TextStyle::new(13.0, 460.0).lh(18.0);
const FONT_SM: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

struct Card {
    key: &'static str,
    title: &'static str,
    copy: &'static str,
    url: &'static str,
    glyph: &'static Icon,
}

const CARDS: &[Card] = &[
    Card {
        key: "card-mdn",
        title: "MDN",
        copy: "HTML, CSS, and media docs",
        url: "https://developer.mozilla.org/",
        glyph: &glyphs::FILE_TEXT,
    },
    Card {
        key: "card-youtube",
        title: "YouTube",
        copy: "HTML5 video playback",
        url: "https://www.youtube.com/",
        glyph: &glyphs::SPARKLE,
    },
    Card {
        key: "card-bbb",
        title: "Big Buck Bunny",
        copy: "Open an MP4 test stream",
        url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/BigBuckBunny.mp4",
        glyph: &glyphs::FILE_IMAGE,
    },
];

pub fn page(s: &State, k: &Kit) -> El {
    let shield = if s.settings.adblock_enabled {
        "Ad blocking is on"
    } else {
        "Ad blocking is off"
    };
    let mut cards = row().gap(12.0).w_full();
    for card in CARDS {
        let url = card.url;
        cards = cards.child(
            row()
                .key(card.key)
                .w(200.0)
                .padding(14.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .fill(k.c.bg_base)
                .border(1.0, k.c.border_muted)
                .on_press(move |s: &mut State| s.navigate_active(url.into()))
                .child(icon(card.glyph, 16.0).color(k.c.text_muted))
                .child(
                    col()
                        .gap(4.0)
                        .child(text(card.title).font(FONT_UI).color(k.c.text_base))
                        .child(text(card.copy).font(FONT_SM).color(k.c.text_muted)),
                ),
        );
    }

    let hero = col()
        .w(640.0)
        .gap(16.0)
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(icon(&icons::MARK, 28.0).color(k.c.text_base))
                .child(text("Rune Browser").font(FONT_TITLE).color(k.c.text_base)),
        )
        .child(
            text("Search or enter an address. Video, fullscreen, and shields stay in this window.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(cards)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(icon(&icons::SHIELD, 14.0).color(k.c.text_muted))
                .child(text(shield).font(FONT_SM).color(k.c.text_muted)),
        );

    col()
        .key("new-tab-page")
        .w_full()
        .h_full()
        .fill(k.c.layer_01)
        .center()
        .child(hero)
}
