# ROADMAP

Rune Browser roadmap. Ship one unchecked `## Now` item at a time. Do not start the next Now item until the current one is checked and moved to `## Done`.

Locked decisions:

- Extensions: ship a first-party Rune extension API. WebView2 and Android `WebView` have no Chrome extension host (`chrome.*`, MV3 manifests, background service workers). Chrome MV2/MV3 compatibility is out of scope rather than shimmed.
- Android: timeboxed spike with a go/no-go gate. Commit to an APK MVP only if the spike passes.

## Now

- [ ] **Extended Settings Menu.** Split the flat pane in `crates/app/src/ui/settings.rs` into sectioned settings (section sub-nav in `State`, kit `ListRow` / `Switch` rows). Desktop first; Settings has no engine dependency.

  Sections:

  - General: homepage, new-tab behavior, startup (restore tabs vs homepage), search-engine presets (named engines plus custom `{}` template with validation).
  - Appearance: theme (already shipped), default zoom / font size.
  - Privacy and security: manage per-site paused hosts (`paused_hosts` is already persisted and only reachable from the shield today). HTTPS-only and block-popups flags may be stored, but stay disabled in the UI until the engine enforces them. Do not ship toggles that do nothing.
  - Data: clear history, clear bookmarks, reset settings, export / import profile.
  - Advanced / About: filter-list auto-refresh interval, engine and version info.

  Schema: add fields to `StoredSettings` in `crates/app/src/profile.rs` with `#[serde(default)]` so legacy `profile.json` still loads. Update `BrowserSettings`, snapshot, and apply in `crates/app/src/lib.rs`. Keep the existing roundtrip / legacy-load test pattern.

  Verify: `cargo test -p app` (new section keys and persistence), `rune check`, manual `rune dev`.

- [ ] **Android spike (go / no-go).** Timeboxed proof that the pinned Rune rev (`668869001c7c`, kept in lockstep with `rune-kit` and `rune-theme-opencode`) can host a real page engine. Do not start the APK MVP until every gate criterion below passes.

  Deliverables:

  - Scaffold check via `rune doctor` / create-rune-app Android workspace. Confirm what `NativeView` maps to on Android, and how a `WebView` embeds in that hierarchy. `WebView` must stay on the UI thread.
  - Thin crate `crates/android` mirroring `crates/desktop` (same `State`, persistence, ad-block wiring). `default_profile_dir()` needs an Android branch: current `$LOCALAPPDATA` / `$HOME` fallbacks are meaningless in the Android sandbox. Use the Rune app-state dir.
  - Backend `crates/engine/src/android_webview.rs` (`#[cfg(target_os = "android")]`). Unsafe / JNI stays in `crates/engine`. Android `WebView` via a JNI / Kotlin host view. `WebViewClient.shouldInterceptRequest` wired to `AdBlocker::check_request`. Lifecycle pause / resume / destroy. Back button maps to history back or pane close. Fullscreen callback.
  - Responsive chrome: `Cx::safe_area()` and `bottom.max(cx.keyboard_inset())` are already in `crates/app/src/view.rs`. Add a compact toolbar / tab overview for phone widths.
  - Design the shared JS bridge with this spike so Extensions E1 does not rebuild it: `EngineCommand::ExecuteScript { tab, script }` and `EngineEvent::WebMessage { tab, json }`. WebView2: `ExecuteScript` + `add_WebMessageReceived`. Android: `evaluateJavascript` + `WebMessageListener` / `addJavascriptInterface`. Validate callback timing and document-created injection order (same path as cosmetic ads in `crates/engine/src/webview2.rs`).

  Gate (all must pass):

  - APK builds.
  - User installs with printed commands. Agents print, never run: `adb install <apk>` then `adb shell am start -n <package>/<activity>`.
  - Loads an HTTPS page.
  - Tab switch works.
  - Ad-block probe (`doubleclick` URL) is blocked.
  - Profile persists across restart.
  - `cargo test -p app` stays green headless.

  No-go: assess GeckoView, or move Android to `## Later` and continue Settings / Extensions on desktop.

- [ ] **Rune Extensions E1 (content scripts).** Own API, userscript model. Depends on Extended Settings landing first, and on the shared JS bridge validated by the Android spike (or an equivalent WebView2-only bridge if Android is no-go).

  - New crate `crates/extensions` (package `rune-extensions`, `#![forbid(unsafe_code)]`). Parse `rune-extension.json`: `name`, `version`, `permissions`, `content_scripts[].matches` / `js` / `css` / `run_at`. Match patterns reuse host helpers from `rune-adblock`. Install from a local folder or zip (start with a path input in Settings, same pattern as custom filter-list URLs).
  - Profile: `StoredExtension { id, name, version, enabled, install_path, permissions }` plus per-extension `storage.json` under the profile dir. New `extensions` field on `Profile` with a serde default.
  - Engine bridge: `EngineCommand::ExecuteScript` and `EngineEvent::WebMessage` as above. Inject with document-created ordering.
  - Safety: scripts run in page context. Install-time warning, per-extension enable toggle, granted-permissions list. No filesystem or network access from JS except allowlisted bridge calls. No remote auto-update in v1. Security review before E1 ships.
  - Settings UI: Extensions section (list, toggle, remove, storage reset).
  - Ship 2–3 in-repo examples (hello-world content script, hide-element, redirect) with fixtures and tests.

  Verify: `cargo test -p rune-extensions`, `cargo test -p app`, `cargo test -p engine`, `rune check`, manual `rune dev`.

## Later

- [ ] **Android APK MVP** (only if the spike passes). Signing keys never in the repo. CI Android job (JDK / NDK + Rust Android target) as an extra asset on `.github/workflows/release.yml`. Downloads and share intents. Sideload instructions. Play Store only after sideload is solid. State the CI and signing commitment explicitly before starting.
- [ ] **Extensions E2.** Declarative request rules fed into `AdBlocker` as extra `FilterSource`s. Toolbar button plus Rune-rendered popup / options pane. Context actions.
- [ ] **Extensions E3.** `.rune-ext.zip` packaging / import with hash display. Developer docs. Optional MV2 / MV3 subset loader scoped as best-effort content scripts only. Documented incompatibilities stay.
- [ ] **Settings follow-ups, engine-gated.** Downloads directory and save-as. Third-party cookie controls. Default-browser prompt (desktop OS registration).
- [ ] **Share.** When Android sideload or E1 is installable, add a `SHARE.md` draft in the PR. Do not post publicly from this repo.

## Done

- [x] Light Windows desktop browser: tabs, WebView2 HTML5 / MSE video and element fullscreen.
- [x] Starter ad blocking plus EasyList / EasyPrivacy and custom filter lists (refresh, subscribe, persist).
- [x] History, bookmarks, persisted settings / session, System / Light / Dark theme.
- [x] Single-pane Settings: theme, ad-block and cosmetic toggles, search URL, homepage, filter lists.
- [x] Headless `MockEngine` tests, Windows release binary, tag-driven GitHub Release.

## Review

Current product is Windows desktop only. `crates/desktop` is a thin binary. `crates/engine` exposes `BrowserEngine` with `MockEngine` (headless and non-Windows fallback) and Windows-only `WebView2Engine`. `platform_engine()` falls back to mock elsewhere. There is no Android crate and no macOS / Linux native engine.

Shared UI is already inset-aware (`safe_area`, `keyboard_inset`) and hot-patchable. Settings persist as `StoredSettings { homepage, search_engine_url, adblock_enabled, paused_hosts, block_cosmetic, theme }`. New fields need serde defaults. Ad-block already injects cosmetic JS via `AddScriptToExecuteOnDocumentCreated`; that is the content-script precedent. `EngineCommand` today is Navigate / Back / Forward / Reload / Stop / Close / Focus / SetVisible — no script execution and no page-to-host message channel. CI and release are Windows-only (`windows-latest`, `rune-browser-windows-x64.exe`).

Sequencing:

```mermaid
flowchart TD
    settings["Extended Settings"] --> extUi["Extensions toggles in Settings"]
    spike["Android spike"] --> bridge["Shared JS bridge"]
    bridge --> androidMvp["Android APK MVP"]
    bridge --> extE1["Extensions E1"]
    settings --> androidMvp
    extE1 --> extE2["Extensions E2 / E3"]
```

Engine-gated Settings and Extensions items stay disabled until the backend can enforce them.

## Risks

- **Engine lock-in.** WebView2 is Windows-only. Android `WebView` lacks Chrome extension hosting and has weaker request interception than WebView2 (WebSocket and some subresource classes differ). Both cap what Settings toggles and extensions can honestly offer.
- **Bridge before features.** `ExecuteScript` / `WebMessage` differ per backend (async callbacks, injection timing). The spike validates the design before E1 builds on it. If Android is no-go, still land a WebView2-only bridge before E1.
- **Security.** Content scripts are arbitrary page-context code. Permission prompts, disabled-until-granted defaults for sensitive permissions, and no auto-update mitigate this. E1 needs a security review before it ships.
- **Profile schema.** Every new persisted field ships with a serde default and a legacy-load test.
- **Release / CI cost.** Android signing secrets and an NDK CI job are commitments to state before the APK MVP, not to add quietly.
- **Agents and devices.** Do not run `adb install` / `am start` from agents. Print the commands.

## Verification

Per phase, from `README.md`:

- `rune check`
- `cargo test -p app`
- `cargo test -p engine`
- `cargo test -p rune-adblock`
- `cargo test -p rune-extensions` once that crate exists
- Manual `rune dev` for Settings and Extensions UI
- Android gate: user-run `adb` commands printed in the spike checklist above
