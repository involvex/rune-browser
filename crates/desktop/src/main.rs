#![forbid(unsafe_code)]

use std::sync::Arc;

fn main() {
    let adblocker = Arc::new(adblock::AdBlocker::with_starter());
    let cache = adblock::default_cache_dir();
    let cached = adblock::load_cached_lists(&cache);
    if !cached.is_empty() {
        adblocker.replace_lists(cached);
    }
    adblock::spawn_list_refresh((*adblocker).clone(), cache);

    let (engine, engine_error) = engine::platform_engine(adblocker.clone());
    rune_browser::desktop_spec()
        .with_init(move || {
            let mut state = rune_browser::State::with_engine(engine, adblocker, engine_error);
            state.enable_persistence(rune_browser::default_profile_dir());
            state
        })
        .run();
}
