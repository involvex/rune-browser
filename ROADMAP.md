# ROADMAP

Rune Browser roadmap. Ship one unchecked `## Now` item at a time. Do not start the next Now item until the current one is checked and moved to `## Done`.

Locked decisions:

- Extensions: ship a first-party Rune extension API. WebView2 and Android `WebView` have no Chrome extension host (`chrome.*`, MV3 manifests, background service workers). Chrome MV2/MV3 compatibility is out of scope rather than shimmed; the E3 follow-up subset loader only translates `manifest.json` `content_scripts` into first-party content scripts.
- Android: timeboxed spike with a go/no-go gate. Commit to an APK MVP only if the spike passes. The `668869001c7c` spike was no-go: `NativeView` is an unbacked stub on Android. A 2026-12-22 re-check of Rune `dev` (`5bc9f5c52531`) found the same stub. A 2026-12-23 re-check of Rune `dev` (`e03219e`) found the same stub: `crates/rune-shell/src/native_view/` still has backends for ios, linux, macos, web, and windows, and Android still compiles `stub.rs`. Upstream closed Android `NativeView` hosting as not planned ([#9577](https://github.com/anomalyco/rune/issues/9577)).

## Now

## Later

- [ ] **Android spike (go / no-go) — no-go on Rune `668869001c7c` and current `dev`.** `rune doctor` and pins passed. The workspace stays on `668869001c7c`. On that pin and on Rune `dev` `e03219e` (re-checked 2026-12-23; earlier `dev` check `5bc9f5c52531`), Android `NativeView` is an unbacked stub: `is_backed()` and `in_window()` stay `false` and `window_handle()` returns `HandleError::Unavailable`. `NativeView::is_supported()` excludes Android. `crates/rune-shell/src/native_view/` has backends for ios, linux, macos, web, and windows; Android still compiles `stub.rs`. Rune's Android host is a GPU `SurfaceView`; there is no child `View` for `android.webkit.WebView`. Loading an HTTPS page, tab switch, and the `doubleclick` probe cannot pass. GeckoView also needs a live Android `View` parent, so it does not bypass the missing host. `rune android build` can package an APK on the current pin, but that would ship Rune chrome plus the mock engine. Upstream closed Android `NativeView` / `WebView` hosting as not planned ([#9577](https://github.com/anomalyco/rune/issues/9577)). Revisit only after a Rune pin that backs Android `NativeView` (or an overlay host). The WebView2-only JS bridge (`ExecuteScript` / `WebMessage`) landed so Extensions E1 can proceed on desktop.
- [ ] **Android APK MVP** (only if a later spike passes). Signing keys never in the repo. CI Android job (JDK / NDK + Rust Android target `aarch64-linux-android`) as an extra asset on `.github/workflows/release.yml`. Once the spike passes, package with `rune android build --release --abi arm64-v8a`. Release signing uses GitHub secrets / env `RUNE_ANDROID_KEYSTORE`, `RUNE_ANDROID_STORE_PASS`, `RUNE_ANDROID_KEY_ALIAS`, and `RUNE_ANDROID_KEY_PASS`; passwords stay off argv. Downloads and share intents. Sideload instructions. Play Store only after sideload is solid. State the CI and signing commitment explicitly before starting. Do not start this while the spike is no-go.
- [ ] **Share tracking-prevention level:** free announcement draft in SHARE.md
- [ ] **Share clear cookies / browsing data:** free announcement draft in SHARE.md
- [ ] **Share single-instance URL handoff:** free announcement draft in SHARE.md
- [ ] **Share find in page:** free announcement draft in SHARE.md
- [ ] **Share print:** free announcement draft in SHARE.md
- [ ] **Share downloads shelf:** free announcement draft in SHARE.md

## Done

- [x] Light Windows desktop browser: tabs, WebView2 HTML5 / MSE video and element fullscreen.
- [x] Starter ad blocking plus EasyList / EasyPrivacy and custom filter lists (refresh, subscribe, persist).
- [x] History, bookmarks, persisted settings / session, System / Light / Dark theme.
- [x] Single-pane Settings: theme, ad-block and cosmetic toggles, search URL, homepage, filter lists.
- [x] **Extended Settings Menu (v1).** Sectioned Settings: General (homepage, new-tab, startup, search presets plus custom `{}` template), Appearance (theme), Privacy (ad-block, cosmetic, paused hosts), Data (clear history, clear bookmarks, reset settings with two-step confirm), Advanced (filter lists, About version). Zoom/font, HTTPS-only, block-popups, filter auto-refresh interval, and export/import deferred.
- [x] **Default zoom.** Settings Appearance presets 50/75/100/125/150/200 persist as `default_zoom_percent` (clamped 50–200) and apply with WebView2 `SetZoomFactor`.
- [x] **Default font size.** Appearance presets Very small / Small / Medium / Large / Very large map to 80/90/100/110/125% root font size via a best-effort document-created CSS injection (WebView2 has no font-size API).
- [x] **HTTPS-only mode.** Typed `http://` URLs upgrade to `https://` except local hosts (`localhost`, `127.0.0.1`, `::1`, `*.local`). Link-click HTTP navigations to non-local hosts cancel in `NavigationStarting`.
- [x] **Block pop-ups.** When enabled, `NewWindowRequested` opens a tab only if `IsUserInitiated`; `target=_blank` clicks still open.
- [x] **Filter-list auto-refresh interval.** Advanced Manual / Daily / Weekly / Monthly. `poll` refreshes when the oldest enabled list cache is missing or older than the interval.
- [x] **Export / import profile.** Data section path fields write and read pretty `profile.json`. Import is two-step confirm, reuses filter-list normalization, and restores extension metadata without copying extension files.
- [x] **Downloads directory.** General path field; empty keeps the system default. When set, per-webview `DownloadStarting` (`ICoreWebView2_4`) auto-saves with ` (1)` / ` (2)` name dedupe. Save-as picker deferred.
- [x] **Downloads save-as picker.** Settings General **Ask where to save each file** persists as `ask_download_save_as` (default off). When on, WebView2 `DownloadStarting` defers and shows a Win32 `IFileSaveDialog` owned by the tab HWND. The downloads folder, or the system Downloads folder, is the starting location. Cancel aborts the download. When off, a set downloads folder still auto-saves with name dedupe.
- [x] **WebView2 JS bridge.** `EngineCommand::ExecuteScript` and `EngineEvent::WebMessage` on MockEngine and WebView2 (`ExecuteScript`, `add_WebMessageReceived`). Document-created cosmetic injection stays on `AddScriptToExecuteOnDocumentCreated`. Android spike no-go; this is the E1 fallback bridge.
- [x] **Rune Extensions E1 (content scripts).** First-party `rune-extension.json` content scripts. Folder install from Settings, per-extension enable toggle, `storage.json`, and `ExecuteScript` injection after navigation. Examples: hello-world, hide-element, redirect-link.
- [x] **Extensions E2 (rules + toolbar popup).** Declarative `request_rules` block/allow host lists compile into `AdBlocker` extra `FilterSource`s. Toolbar extensions button, Rune-rendered popup, and Settings rule summaries. Context actions deferred.
- [x] **Extensions E2 follow-up.** Page-scoped `request_rules.matches` compile to `$domain=` filters (empty/`<all_urls>` stays global). Manifest `actions` show in the toolbar popup when the extension is enabled and the active tab matches, and run via `ExecuteScript`. Native WebView2 context menu and full URL-glob rule fidelity deferred.
- [x] **Extensions E3.** `.rune-ext.zip` packaging / import with zip-slip rejection. Settings show a `sha256:` content hash over the manifest and referenced assets. Developer docs in `crates/extensions/README.md`. Optional MV2 / MV3 subset loader deferred.
- [x] **Extensions native context menu.** Matching enabled `actions` also appear in the WebView2 right-click menu (`ContextMenuRequested`); selecting one runs the action JS on that tab via `ContextMenuItemSelected`. Full URL-glob fidelity for `request_rules.matches` still deferred.
- [x] **Full URL-glob fidelity for `request_rules.matches`.** Scheme, path, and exact-host vs `*.` wildcard are honored. Global and `*://*.host/*` patterns stay filter lines (`$domain=`); specific-scheme, specific-path, and exact-host patterns enforce at request-check time via a scoped checker on the shared `AdBlocker`, matched against the full initiator URL.
- [x] **Extensions E3 follow-up (MV2/MV3 subset loader).** A folder or `.rune-ext.zip` with a Chrome `manifest.json` (MV2/MV3) and no `rune-extension.json` loads best-effort content scripts only: `content_scripts` convert directly (`matches`/`exclude_matches`/`js`/`css`/`run_at`), `__MSG__` names resolve via `default_locale`, and non-host permissions carry over (`storage` gates storage). `background`, toolbar `action`, `declarative_net_request`, and other non-content features are not loaded and surface as per-extension load warnings in Settings; no `chrome.*` shim, top-frame page context only. `exclude_matches` also works in first-party manifests.
- [x] Headless `MockEngine` tests, Windows release binary, tag-driven GitHub Release.
- [x] **Share.** Desktop Extended Settings, E1 content scripts, E2 request rules, E2 follow-up popup actions, E3 `.rune-ext.zip` packaging, and the MV2/MV3 content-script subset loader are installable; `SHARE.md` is drafted. When Android sideload lands, refresh the draft. Do not post publicly from this repo.
- [x] **Default-browser prompt (desktop OS registration).** Desktop writes HKCU ProgId `RuneBrowserURL`, StartMenuInternet `RuneBrowser`, and RegisteredApplications `Rune Browser` so the app appears in Default apps. Settings General shows registration status and opens `ms-settings:defaultapps?registeredAppUser=Rune%20Browser`. Windows UserChoice is left untouched. Command-line HTTP(S) URLs and local HTML paths open after session restore.
- [x] **Tracking-prevention level control.** Settings Privacy persists `tracking_prevention_level` (`none` / `basic` / `balanced` / `strict`, default Balanced). The engine applies `ICoreWebView2Profile3::SetPreferredTrackingPreventionLevel` on setter and tab bind. Missing profile values load as Balanced. Tracking prevention restricts classified trackers and is separate from a third-party-cookie policy.
- [x] **Clear cookies / browsing data.** Settings Data has two-step **Clear cookies** and **Clear browsing data** actions. Cookies use `ICoreWebView2CookieManager::DeleteAllCookies` plus `ICoreWebView2Profile2::ClearBrowsingData(COOKIES)`. Browsing data also clears cache, site storage, download history, autofill, passwords, WebView2 browsing history, and service workers. Both wipe first-party cookies. These are data-clear controls, not a third-party-cookie policy.
- [x] **Single-instance handoff for default-browser launches.** The first desktop process holds `instance.lock` in the profile folder. A later process writes the launch URL into `handoff/` and exits. The running window drains those files, opens HTTP(S)/file URLs in a tab, and ignores other payloads. A launch with no URL is a focus ping.
- [x] **Find in page.** `Ctrl+F` / toolbar opens a find bar. The engine uses WebView2 `ICoreWebView2_28::Find` with the default find dialog suppressed. Enter / F3 / Shift+F3 step matches. Older runtimes skip find and surface an engine error.
- [x] **Print.** `Ctrl+P` opens the WebView2 print dialog (`ICoreWebView2_16::ShowPrintUI`). Older runtimes skip print.
- [x] **Downloads shelf.** Toolbar / `Ctrl+J` lists recent downloads with Open and Folder actions. Completed files persist in `profile.json`. Save-as and folder download stay as they are.
- [x] **Share default-browser registration.** `SHARE.md` drafts a free announcement: Rune Browser registers as a Windows default-browser candidate; Settings General opens Default apps so the user can pick it. Do not post publicly from this repo.
- [x] **Share downloads save-as picker.** `SHARE.md` drafts a free announcement: Settings General **Ask where to save each file** opens a Save dialog for each download; cancel aborts. Do not post publicly from this repo.
- [x] **Third-party cookie controls (spike) — no-go on `webview2-com` 0.39.1.** Workspace pin is `webview2-com` 0.39.1 (latest on crates.io as of this spike). `ICoreWebView2CookieManager` exposes CreateCookie / CopyCookie / GetCookies / AddOrUpdateCookie / DeleteCookie / DeleteCookies / DeleteCookiesWithDomainAndPath / DeleteAllCookies. No CookieManager2, no BlockThirdPartyCookies, no third-party policy method. Microsoft CookieManager docs list only those CRUD methods ([ICoreWebView2CookieManager](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2cookiemanager)). WebView2Feedback issue [#4336](https://github.com/MicrosoftEdge/WebView2Feedback/issues/4336) (Disable third party cookies) is still open; Microsoft replied that tracking prevention is not the same as Edge's Block third-party cookies setting. `ICoreWebView2Profile3::PreferredTrackingPreventionLevel` exists (None / Basic / Balanced / Strict); `ICoreWebView2EnvironmentOptions5::EnableTrackingPrevention` defaults on. Tracking prevention restricts classified trackers, not all third-party cookies. Default tracking prevention is already Balanced. The environment is created once in `crates/engine/src/webview2.rs` `create_environment()` with `options=None`. `AdditionalBrowserArguments` can only be set at environment create; a Settings toggle cannot apply Chromium flags without restarting the environment/app. `--disable-features` for third-party cookies is unverified. Edge enterprise policy `BlockThirdPartyCookies` is a machine/user Edge policy, not a WebView2 app API; do not write registry policy from this browser. `DeleteAllCookies` / ClearBrowsingData(COOKIES) wipe first-party cookies too. No Settings toggle, persisted cookie flag, or Chromium flag. Revisit only if WebView2 ships a third-party-cookie policy API.

## Review

Current product is Windows desktop only. `crates/desktop` is a thin binary. `crates/engine` exposes `BrowserEngine` with `MockEngine` (headless and non-Windows fallback) and Windows-only `WebView2Engine`. `platform_engine()` falls back to mock elsewhere. There is no Android crate and no macOS / Linux native engine.

Shared UI is already inset-aware (`safe_area`, `keyboard_inset`) and hot-patchable. Settings persist as `StoredSettings { homepage, search_engine_url, adblock_enabled, paused_hosts, block_cosmetic, theme, startup_behavior, new_tab_behavior, search_preset, default_zoom_percent, font_size, https_only, block_popups, filter_refresh_interval, downloads_dir, ask_download_save_as, tracking_prevention_level }` plus `extensions`. New fields need serde defaults. Engine trait setters (`set_zoom_factor`, `set_font_size_percent`, `set_https_only`, `set_block_popups`, `set_download_dir`, `set_ask_download_save_as`, `set_tracking_prevention_level`) store shared WebView2 state so later tabs inherit them. Settings Data **Clear cookies** and **Clear browsing data** call `clear_cookies` / `clear_browsing_data` on the engine. Ad-block already injects cosmetic JS via `AddScriptToExecuteOnDocumentCreated`; that is the content-script precedent. The engine now has `ExecuteScript` / `WebMessage` on MockEngine and WebView2. E1 content scripts inject with `ExecuteScript` after navigation. E2 `request_rules` compile into extra ad-block filter sources; wildcard-host matches use `$domain=`, and scheme/path/exact-host patterns enforce at request-check time against the full initiator URL. Popup `actions` run matching JS on the active tab; matching enabled actions also appear in the WebView2 native right-click menu. E3 installs a folder or `.rune-ext.zip` and stores a content hash on `StoredExtension.source_hash`. A Chrome `manifest.json` folder or zip without `rune-extension.json` loads through the MV2/MV3 subset loader (`crates/extensions/src/chrome.rs`): only `content_scripts` convert, everything else (background, `action`, `declarative_net_request`, ...) is dropped with a load warning persisted on the extension; first-party manifests win when both exist. Android `NativeView` on the current pin and on current Rune `dev` (`e03219e`, re-checked 2026-12-23) is an unbacked stub, so there is still no Android crate or page engine. Third-party cookie policy is no-go on the pinned `webview2-com` 0.39.1 bindings: `ICoreWebView2CookieManager` is CRUD-only, tracking prevention is not a third-party-cookie toggle, and `AdditionalBrowserArguments` is environment-create-only. Desktop registers as a Windows default-browser candidate under HKCU and opens Default apps from Settings; it does not write UserChoice. A later process started with an HTTP(S) URL hands that URL to the running instance through the profile `handoff/` folder. Find in page uses WebView2 `ICoreWebView2_28::Find`. `Ctrl+P` opens the WebView2 print dialog through `ICoreWebView2_16::ShowPrintUI`. Downloads can auto-save to a chosen folder or, when **Ask where to save each file** is on, prompt with a Win32 Save dialog. The downloads shelf lists recent files and can open a file or reveal its folder. Settings Privacy sets tracking prevention to None / Basic / Balanced / Strict through `ICoreWebView2Profile3`. Settings Data can clear cookies and broader WebView2 browsing data; both wipe first-party cookies. CI and release are Windows-only (`windows-latest`, `rune-browser-windows-x64.exe`).

Sequencing:

```mermaid
flowchart TD
    settings["Extended Settings"] --> extUi["Extensions toggles in Settings"]
    spike["Android spike no-go"] --> later["Android Later"]
    bridge["WebView2 JS bridge"] --> extE1["Extensions E1"]
    settings --> extE1
    extE1 --> extE2["Extensions E2 / E3"]
```

Engine-gated Settings and Extensions items stay disabled until the backend can enforce them.

## Risks

- **Engine lock-in.** WebView2 is Windows-only. Android `WebView` lacks Chrome extension hosting and has weaker request interception than WebView2 (WebSocket and some subresource classes differ). Both cap what Settings toggles and extensions can honestly offer.
- **Cookie policy.** On `webview2-com` 0.39.1, WebView2 exposes cookie CRUD and tracking prevention, not a third-party-cookie policy. Do not add a Settings toggle the engine cannot enforce. Tracking-prevention level is a Privacy control. Clear cookies / browsing data is a Data control that also deletes first-party cookies.
- **Bridge before features.** `ExecuteScript` / `WebMessage` differ per backend (async callbacks, injection timing). Android was no-go on this pin; the WebView2-only bridge is in place for E1. Cosmetic scripts still use document-created injection, which runs before page scripts; `ExecuteScript` is a later evaluate.
- **Android NativeView.** On Rune `668869001c7c` and current `dev` (`e03219e`), Android `NativeView` cannot host a child `WebView`. GeckoView has the same parent-view requirement. Upstream closed that host as not planned ([#9577](https://github.com/anomalyco/rune/issues/9577)).
- **Security.** Content scripts are arbitrary page-context code. Permission prompts, disabled-until-granted defaults for sensitive permissions, and no auto-update mitigate this. E1 needs a security review before it ships.
- **Profile schema.** Every new persisted field ships with a serde default and a legacy-load test.
- **Release / CI cost.** Android signing secrets and an NDK CI job are commitments stated before the APK MVP starts. Signing keys never enter the repo. Release signing uses `RUNE_ANDROID_KEYSTORE`, `RUNE_ANDROID_STORE_PASS`, `RUNE_ANDROID_KEY_ALIAS`, and `RUNE_ANDROID_KEY_PASS`. Packaging is `rune android build --release --abi arm64-v8a`. That job stays off until the spike passes.
- **Agents and devices.** Do not run `adb install` / `am start` from agents. Print the commands.

## Verification

Per phase, from `README.md`:

- `rune check`
- `cargo test -p app`
- `cargo test -p desktop`
- `cargo test -p engine`
- `cargo test -p rune-adblock`
- `cargo test -p rune-extensions` once that crate exists
- Manual `rune dev` for Settings and Extensions UI
- Android gate: user-run `adb` commands printed in the spike checklist above
