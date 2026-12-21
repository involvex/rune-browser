use rune::{El, TextStyle, col, row, text};
use rune_kit::Kit;

use crate::State;

const FONT_TITLE: TextStyle = TextStyle::new(22.0, 620.0).lh(28.0).tracking(-0.2);
const FONT_UI: TextStyle = TextStyle::new(13.0, 460.0).lh(18.0);
const FONT_SM: TextStyle = TextStyle::new(12.0, 440.0).lh(16.0);

struct Card {
    key: &'static str,
    title: &'static str,
    copy: &'static str,
    url: &'static str,
}

const CARDS: &[Card] = &[
    Card {
        key: "card-mdn",
        title: "MDN",
        copy: "HTML, CSS, and media docs",
        url: "https://developer.mozilla.org/",
    },
    Card {
        key: "card-youtube",
        title: "YouTube",
        copy: "HTML5 video playback",
        url: "https://www.youtube.com/",
    },
    Card {
        key: "card-bbb",
        title: "Big Buck Bunny",
        copy: "Open an MP4 test stream",
        url: "https://commondatastorage.googleapis.com/gtv-videos-bucket/sample/BigBuckBunny.mp4",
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
            col()
                .key(card.key)
                .w(200.0)
                .padding(14.0)
                .gap(6.0)
                .radius(8.0)
                .fill(k.c.bg_base)
                .border(1.0, k.c.border_muted)
                .on_press(move |s: &mut State| s.navigate_active(url.into()))
                .child(text(card.title).font(FONT_UI).color(k.c.text_base))
                .child(text(card.copy).font(FONT_SM).color(k.c.text_muted)),
        );
    }

    col()
        .key("new-tab-page")
        .w_full()
        .h_full()
        .padding(28.0)
        .gap(18.0)
        .fill(k.c.layer_01)
        .child(text("Rune Browser").font(FONT_TITLE).color(k.c.text_base))
        .child(
            text("Search or enter an address. Video, fullscreen, and shields stay in this window.")
                .font(FONT_UI)
                .color(k.c.text_muted),
        )
        .child(cards)
        .child(text(shield).font(FONT_SM).color(k.c.text_muted))
}
