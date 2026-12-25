#![forbid(unsafe_code)]

mod default_browser;
mod downloads;
mod instance;

use std::sync::{Arc, Mutex};

use rune::Waker;

fn main() {
    let launch_url = rune_browser::launch_url_from_args(std::env::args().skip(1));
    let profile_dir = rune_browser::default_profile_dir();
    let instance = match instance::claim(&profile_dir, launch_url.as_deref()) {
        Ok(instance::Claim::Secondary) => return,
        Ok(instance::Claim::Primary(primary)) => Some(Arc::new(Mutex::new(primary))),
        Err(err) => {
            eprintln!("rune-browser: single-instance lock skipped: {err}");
            None
        }
    };
    if let Err(err) = rune::set_app_icon(include_bytes!("icon.png").to_vec()) {
        eprintln!("rune-browser: window icon skipped: {err}");
    }
    if let Err(err) = default_browser::register_current_exe() {
        eprintln!("rune-browser: default-browser registration skipped: {err}");
    }
    let adblocker = Arc::new(adblock::AdBlocker::with_starter());
    let (engine, engine_error) = engine::platform_engine(adblocker.clone());
    let handoff_rx = instance.as_ref().and_then(|slot| {
        slot.lock()
            .ok()
            .and_then(|mut primary| primary.take_receiver())
    });
    let watch_slot = instance.clone();
    rune_browser::desktop_spec()
        .with_init(move || {
            let mut state = rune_browser::State::with_engine(engine, adblocker, engine_error);
            state.enable_persistence(rune_browser::default_profile_dir());
            state.enable_filter_lists(adblock::default_cache_dir());
            if let Some(url) = launch_url.clone() {
                state.open_launch_url(url);
            }
            if let Some(rx) = handoff_rx {
                state.attach_launch_handoff(rx);
            }
            if let Some(slot) = watch_slot {
                state.attach_launch_watch(Box::new(move |waker: Waker| {
                    if let Ok(mut primary) = slot.lock() {
                        primary.start_watch(waker);
                    }
                }));
            }
            state.attach_default_browser(
                default_browser::current_status(),
                default_browser::open_default_apps_settings,
                default_browser::current_status,
            );
            state.attach_download_open(downloads::open_download);
            state
        })
        .titlebar(rune::Titlebar::new(rune_browser::TITLEBAR_H))
        .run();
    drop(instance);
}
