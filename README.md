# rune-browser

A light Rune desktop browser with tabbed WebView2 pages, HTML5 video, ad blocking, history, and bookmarks. Settings are sectioned: homepage, startup, new-tab, search presets, downloads folder and save-as, default-browser registration, theme, privacy including tracking-prevention level, data tools including clear cookies and browsing data, filter lists, and first-party extensions with content scripts, page-scoped request rules, toolbar actions, `.rune-ext.zip` install / export with a content hash, and a best-effort Chrome MV2/MV3 `manifest.json` content-scripts-only loader. Settings, open tabs, history, bookmarks, list subscriptions, and installed extensions persist in the local app-state folder. The engine can evaluate page script and receive `window.chrome.webview.postMessage` payloads. A second launch with an HTTP(S) URL hands that URL to the running window. `Ctrl+F` finds text on the current page. `Ctrl+P` opens the print dialog. `Ctrl+J` opens the downloads shelf, where an in-progress file can be paused, resumed, or cancelled. Android is not supported on the current Rune pin (`668869001c7c`) or on Rune `dev` (`e03219e`, re-checked 2026-12-23): `NativeView` is still an unbacked stub there. Developer docs for the extension manifest live in `crates/extensions/README.md`.

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/` for live updates. Struct/state or signature changes rebuild and relaunch.

## Verify

```sh
rune check
cargo test -p rune-adblock
cargo test -p rune-extensions
cargo test -p app
cargo test -p desktop
```

## Release

From a clean `main` that is not behind `origin/main`:

```powershell
.\scripts\release.ps1                  # patch: 0.1.1 -> 0.1.2
.\scripts\release.ps1 -Bump minor
.\scripts\release.ps1 -Bump major
.\scripts\release.ps1 -Version 0.1.5
.\scripts\release.ps1 -DryRun
.\scripts\release.ps1 -Yes
```

The script bumps the workspace version, writes `CHANGELOG.md` from commits since the last `v*` tag, commits, creates an annotated tag, and pushes. Pushing the tag starts the GitHub Release workflow.

## Rune pin

Pinned to Rune `dev` revision `668869001c7c`. Update `rune`, `rune-kit`, `rune-theme-opencode` together, then run `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
