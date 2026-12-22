#![forbid(unsafe_code)]

mod default_browser;

use std::sync::Arc;

fn main() {
    if let Err(err) = rune::set_app_icon(include_bytes!("icon.png").to_vec()) {
        eprintln!("rune-browser: window icon skipped: {err}");
    }
    if let Err(err) = default_browser::register_current_exe() {
        eprintln!("rune-browser: default-browser registration skipped: {err}");
    }
    let launch_url = rune_browser::launch_url_from_args(std::env::args().skip(1));
    let adblocker = Arc::new(adblock::AdBlocker::with_starter());
    let (engine, engine_error) = engine::platform_engine(adblocker.clone());
    rune_browser::desktop_spec()
        .with_init(move || {
            let mut state = rune_browser::State::with_engine(engine, adblocker, engine_error);
            state.enable_persistence(rune_browser::default_profile_dir());
            state.enable_filter_lists(adblock::default_cache_dir());
            if let Some(url) = launch_url.clone() {
                state.open_launch_url(url);
            }
            state.attach_default_browser(
                default_browser::current_status(),
                default_browser::open_default_apps_settings,
                default_browser::current_status,
            );
            state
        })
        .titlebar(rune::Titlebar::new(rune_browser::TITLEBAR_H))
        .run();
}
