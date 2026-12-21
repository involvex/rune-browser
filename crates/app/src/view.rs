//! Hot-patchable browser chrome. Keep view bodies in this file and `ui/*.rs`.

use rune::{Cx, El, col};
use rune_kit::root;

use crate::ui;
use crate::State;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let k = rune_theme_opencode::kit(dark);
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());
    let mut layer = Vec::new();

    let mut body = col()
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom_pad)
        .pl(left)
        .fill(k.c.bg_base);

    if !s.fullscreen {
        let viewport = cx.layout_size("tab-strip").map(|size| size[0]);
        let shield = ui::chrome::toolbar(s, k);
        body = body
            .child(ui::chrome::titlebar(k, crate::TITLE))
            .child(ui::chrome::tab_strip(s, k, viewport))
            .child(shield)
            .child(ui::chrome::progress_hairline(s, k));
        ui::shield::overlay(s, k, &mut layer);
        if let Some(err) = &s.engine_error {
            body = body.child(ui::chrome::error_banner(err, k));
        }
    }

    body = body.child(ui::chrome::content(s, k).grow(1.0));
    root(body, layer)
}
