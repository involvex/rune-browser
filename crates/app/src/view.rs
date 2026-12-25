//! Hot-patchable browser chrome. Keep view bodies in this file and `ui/*.rs`.

use rune::{Color, Cx, El, Titlebar, col};
use rune_kit::root;

use crate::State;
use crate::ui;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = s.settings.theme.is_dark(cx.system_dark());
    let k = rune_theme_opencode::kit(dark);
    let [top, right, bottom, left] = cx.safe_area();
    let bottom_pad = bottom.max(cx.keyboard_inset());
    let mut layer = Vec::new();
    // Replaces the native caption. Without this the Windows accent paints a second bar.
    if s.fullscreen {
        cx.set_titlebar(Titlebar::new(1.0).controls(false));
    } else {
        cx.set_titlebar(Titlebar::new(ui::TITLEBAR_H));
        cx.caption_color(if dark { Color::WHITE } else { Color::BLACK });
    }
    let insets = cx.chrome_insets();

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
            .child(ui::chrome::titlebar(
                k,
                "Rune",
                insets.leading,
                insets.trailing,
            ))
            .child(ui::chrome::tab_strip(s, k, viewport))
            .child(shield)
            .child(ui::chrome::progress_hairline(s, k));
        if s.find_open {
            body = body.child(ui::find::bar(s, k));
        }
        ui::shield::overlay(s, k, &mut layer);
        ui::extensions_popup::overlay(s, k, &mut layer);
        if let Some(err) = &s.engine_error {
            body = body.child(ui::chrome::error_banner(err, k));
        }
    }

    body = body.child(ui::chrome::content(s, k).grow(1.0));
    root(body, layer)
}
