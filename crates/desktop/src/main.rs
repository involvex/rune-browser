#![forbid(unsafe_code)]

use std::sync::Arc;

fn main() {
    if let Err(err) = rune::set_app_icon(include_bytes!("icon.png").to_vec()) {
        eprintln!("rune-browser: window icon skipped: {err}");
    }
    let adblocker = Arc::new(adblock::AdBlocker::with_starter());
    let (engine, engine_error) = engine::platform_engine(adblocker.clone());
    rune_browser::desktop_spec()
        .with_init(move || {
            let mut state = rune_browser::State::with_engine(engine, adblocker, engine_error);
            state.enable_persistence(rune_browser::default_profile_dir());
            state.enable_filter_lists(adblock::default_cache_dir());
            state
        })
        .titlebar(rune::Titlebar::new(rune_browser::TITLEBAR_H))
        .run();
}
