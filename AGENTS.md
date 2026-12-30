# AGENTS.md

## Commands

- `rune dev` — desktop hot reload / watch-and-restart
- `rune check` — verify pins and `cargo check`
- `cargo test -p rune-adblock` — ad-block unit tests (`-p adblock` is ambiguous with the crates.io engine)
- `cargo test -p rune-extensions` — content-script manifest, match, bundle, and zip package tests
- `cargo test -p engine` — mock engine tests
- `cargo test -p app` — headless shell tests
- `cargo test -p desktop` — default-browser registration plan tests
- `.\scripts\release.ps1` — patch bump, changelog, commit, annotated `v*` tag, and push (`-Bump minor|major`, `-Version`, `-DryRun`, `-Yes`)

## Layout

- `crates/app` — shared UI (`view.rs` and `src/ui/**/*.rs` are hot-patchable)
- `crates/desktop` — thin native binary; injects WebView2 + ad blocker
- `crates/engine` — `BrowserEngine` trait, `MockEngine`, Windows WebView2 backend (`ExecuteScript` / `WebMessage`)
- `crates/adblock` — package `rune-adblock`, lib name `adblock`; wraps `adblock-rust`
- `crates/extensions` — package `rune-extensions`, lib name `extensions`; parses `rune-extension.json` plus the Chrome `manifest.json` content-script subset
- `.agents/skills` — project agent skills

## Conventions

- Keep `rune`, `rune-kit`, and `rune-theme-opencode` on one URL + rev.
- Prefer `rune_theme_opencode::kit` semantic colors over raw hex.
- Pad with `Cx::safe_area()` and `Cx::keyboard_inset()`.
- Keep `crates/app`, `crates/desktop`, `crates/adblock`, and `crates/extensions` `#![forbid(unsafe_code)]`. COM stays in `crates/engine`.

## Gotchas

- Do not vendor Rune Kotlin sources; xtask loads them from the workspace Rune pin (git URL+rev or path).
- Do not run `adb install` / `am start` from agents; print the commands instead.
- Prefer shared `CARGO_TARGET_DIR`; avoid `[build] target-dir` in `.cargo/config.toml`.
- Project skill `rune-ui` is the native UI skill; it is not the personal OpenCode ui-outline skill.
- Create the WebView2 environment on the UI thread before `rune::run`. Controllers are created from `poll` once each tab `NativeView` is in a window.
- `adblock-rust` defaults to the `single-thread` feature (`Rc`); this workspace disables that so the engine can live behind `Arc<RwLock<_>>`.
- The local ad-block crate is `rune-adblock` because the crates.io package is also named `adblock`.
- Desktop calls `App::titlebar` before `run`. Without it Windows keeps the accent caption above the in-app strip. `Cx::set_titlebar` only restyles a window that already has one, and hot reload does not apply it.
- Windows 10/11 UserChoice hashes block writing the default browser. Desktop registers HKCU ProgId / capabilities only; Settings opens `ms-settings:defaultapps`. Do not write UserChoice.

## Current work

- See `ROADMAP.md`. Find in page, Print, the downloads shelf, downloads pause/resume/cancel, and the matching share drafts are in `## Done`. `## Now` is empty. Remainder in `## Later`: Android spike/APK (gated). Third-party cookie spike is no-go on `webview2-com` 0.39.1 (CRUD-only CookieManager, no third-party policy). Android spike remains no-go: `NativeView` is an unbacked stub on the current pin and on current Rune `dev` (`e03219e`, re-checked 2026-12-23). Extensions are a first-party Rune API, not Chrome MV2/MV3 — the loader only translates `manifest.json` `content_scripts`, with no `chrome.*` shim.

## Skills

- `.agents/skills/rune-ui/SKILL.md`
- `.agents/skills/rune-cli/SKILL.md`
- `.agents/skills/rune-kit/SKILL.md`

## Learned preferences

## Learned workspace facts

- WebView2 runtime is the Windows page engine; HTML5 `<video>`, MSE, and element fullscreen go through that control.
- The desktop profile lives in `profile.json` under the Rune app-state dir (`%LOCALAPPDATA%\rune-browser` on Windows). Headless `State::default()` stays in-memory unless `enable_persistence` is called. New `StoredSettings` fields and top-level profile lists such as `downloads` need serde defaults and a legacy-load test. The desktop binary holds `instance.lock` in that folder; a later process writes `handoff/*.url` and exits so the running window can open the URL.
- Filter lists cache under `%LOCALAPPDATA%\rune-browser\adblock`. Desktop calls `enable_filter_lists`; headless tests do not download lists.
- Theme is `system`, `light`, or `dark` on `settings.theme` in `profile.json`. `system` follows the OS; missing values stay `system`. Startup is `restore_tabs` or `homepage`; new-tab is `new_tab_page` or `homepage`; `search_preset` is `duckduckgo`, `google`, `bing`, `brave`, or `custom`. Legacy profiles keep restore-tabs / new-tab-page / DuckDuckGo defaults.
- On Rune `668869001c7c` and current `dev` (`e03219e`, re-checked 2026-12-23), Android `NativeView` is an unbacked stub (`in_window` is false). Upstream closed Android `NativeView` hosting as not planned ([#9577](https://github.com/anomalyco/rune/issues/9577)). Do not start an Android WebView backend until a pin hosts child Views. Packaging is `rune android build --release --abi arm64-v8a`.
- Shared JS bridge: `EngineCommand::ExecuteScript` and `EngineEvent::WebMessage`. Cosmetic filters still inject with `AddScriptToExecuteOnDocumentCreated`. Find in page uses `EngineCommand::FindStart` / `FindNext` / `FindPrevious` / `FindStop` and `EngineEvent::FindResult`. WebView2 maps those onto `ICoreWebView2_28::Find` and `ICoreWebView2Environment15::CreateFindOptions`, with `SuppressDefaultFindDialog`. Older runtimes skip find. Print uses `EngineCommand::Print`; WebView2 maps that onto `ICoreWebView2_16::ShowPrintUI` with the browser print dialog. Older runtimes skip print. Downloads report `EngineEvent::DownloadUpdated` from `DownloadStarting` / `ICoreWebView2DownloadOperation::StateChanged`. Pause / resume / cancel use `EngineCommand::PauseDownload` / `ResumeDownload` / `CancelDownload`. WebView2 retains each live `ICoreWebView2DownloadOperation` by download id. A user pause reports `COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED` with `COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED`; that maps to shelf status Paused and keeps the operation so Resume can run. The shelf persists completed rows in `profile.json`; leftover in-progress or paused rows load as interrupted. Open file / folder is attached by the desktop binary.
- E1 extensions install from a local folder (`rune-extension.json`). They start disabled. Scripts inject with `ExecuteScript` after navigation. Per-extension `storage.json` lives under the profile `extensions/<id>/` dir.
- E2 `request_rules` compile to extra filter sources. Empty matches and `<all_urls>` stay global (`||host^`); `*://*.host/*` patterns compile to `$domain=`. Patterns with a specific scheme, path, or exact host are enforced at request time: `extensions::scoped_checker` installs an `adblock::ScopedChecker` on the shared `AdBlocker` in `rebuild_blocker`, matched against the full initiator URL (allow wins over block). Rebuild the blocker from cached lists plus enabled extensions. Manifest `actions` appear in the toolbar popup when the extension is enabled and the active tab matches. Pressing an action runs its JS with `ExecuteScript` and the same storage prelude as content scripts. Matching enabled actions also appear in the WebView2 native right-click menu (`ContextMenuRequested` on `ICoreWebView2_11`); the app syncs entries with `EngineCommand::SetContextMenuItems` and runs selections from `EngineEvent::ContextMenuItemSelected`.
- E3 accepts a folder or `.rune-ext.zip`. Import rejects zip-slip names before extraction. The displayed `sha256:` hash covers the manifest file plus referenced js/css assets in sorted path order, so folder and zip installs of the same files match. Developer docs: `crates/extensions/README.md`. The MV2/MV3 subset loader (`crates/extensions/src/chrome.rs`) converts a folder/zip with `manifest.json` and no `rune-extension.json` to `content_scripts` only (`matches`/`exclude_matches`/`js`/`css`/`run_at`, `__MSG__` name via `default_locale`, non-host permissions; `storage` gates storage). `background`/`action`/`declarative_net_request`/etc. are not loaded — short warnings persist on `LoadedExtension.warnings` -> `StoredExtension.load_warnings` and show in Settings. No `chrome.*` APIs; top-frame page context only. Hash/packaging use the origin manifest file name, so Chrome exports keep `manifest.json`. `exclude_matches` also works in first-party manifests; `rune-extension.json` wins when both exist.
- Settings follow-ups persist `default_zoom_percent` (100, clamp 50–200), `font_size` (`medium`), `https_only`/`block_popups` (false), `filter_refresh_interval` (`manual`), `downloads_dir` (empty), `ask_download_save_as` (false), and `tracking_prevention_level` (`balanced`). Engine setters store those on WebView2 `Shared`. Zoom uses `SetZoomFactor`; font size is best-effort CSS injection; HTTPS-only exempts localhost / `127.0.0.1` / `::1` / `*.local`. `DownloadStarting` is per-webview on `ICoreWebView2_4` with name dedupe. When ask-save-as is on, the engine defers the download and shows `IFileSaveDialog`; cancel aborts. Tracking prevention uses `ICoreWebView2_13::Profile` then `ICoreWebView2Profile3::SetPreferredTrackingPreventionLevel` on setter and tab bind; missing `_13` / Profile3 keeps the runtime default. COM for the dialog and Profile3 stays in `crates/engine`. Settings Data **Clear cookies** calls `ICoreWebView2_2::CookieManager` `DeleteAllCookies` and `ICoreWebView2Profile2::ClearBrowsingData(COOKIES)`. **Clear browsing data** also clears cache, site storage, download history, autofill, passwords, WebView2 browsing history, and service workers. Both wipe first-party cookies; they are not a third-party-cookie policy. If no tab webview is bound yet, the clear waits until `bind_controller`. WebView2 cookie APIs are CRUD plus tracking prevention; there is no third-party-cookie policy on `webview2-com` 0.39.1. The environment is created once in `create_environment()` with `options=None`. Desktop registers `RuneBrowserURL` / `Rune Browser` under HKCU and handles launch URLs from argv.
- CI is Windows-only and denies Clippy warnings: `cargo clippy --workspace --all-targets -- -D warnings`, plus `cargo test --workspace` and `cargo fmt --all -- --check`. Root `[workspace.lints]` deny `dbg_macro`, await-holding-lock, and `undocumented_unsafe_blocks`; `unwrap_used` / `expect_used` / `todo` are warn and fail CI under `-D warnings`. `rune.toml` `[dev].bin` is `rune-browser`.
