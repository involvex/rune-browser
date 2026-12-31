# Rune Browser

A light Windows desktop browser built on Rune and Microsoft Edge
WebView2: tabbed pages, HTML5 video, ad blocking, history, bookmarks,
downloads, find in page, print, and first-party content-script
extensions. Settings, open tabs, history, bookmarks, downloads, filter
lists, and installed extensions persist locally in
`%LOCALAPPDATA%\rune-browser`.

![Rune Browser new-tab page with the address bar, toolbar buttons, and shortcut cards](docs/screenshots/new-tab.png)

## Download for Windows

The current release is
[v0.1.5](https://github.com/involvex/rune-browser/releases/tag/v0.1.5).
Download `rune-browser-windows-x64.exe` (about 56 MB, single file, no
installer) from the
[GitHub Releases page](https://github.com/involvex/rune-browser/releases/tag/v0.1.5)
and double-click it. The only prerequisite is the
[Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/),
which most Windows 10/11 PCs already have.

Quick start:

1. Download and run `rune-browser-windows-x64.exe`.
2. Type an address or a search in the address bar and press Enter.
3. Open [Settings](docs/user-guide.md#settings) from the gear button in
   the toolbar to set your homepage, search engine, theme, downloads
   folder, and privacy options.

New to Rune Browser? Start with the
[Getting started guide](docs/getting-started.md). If Windows SmartScreen
warns about the download, see
[Troubleshooting](docs/troubleshooting.md#windows-smartscreen-blocks-the-download).

## Features

- **Tabbed WebView2 browsing** with HTML5 video, media playback, and
  element fullscreen inside the app window, plus back, forward, reload,
  and stop controls.
- **Ad and tracker blocking** on by default: built-in starter rules plus
  EasyList and EasyPrivacy, custom filter lists, cosmetic hiding, a
  per-site shield with a blocked count, HTTPS-only mode, and pop-up
  blocking. See [Privacy and ad blocking](docs/privacy-and-adblock.md).
- **Find in page** (`Ctrl+F`), **print** (`Ctrl+P`), and a **downloads
  shelf** (`Ctrl+J`) where files can be paused, resumed, or cancelled.
- **History**, **bookmarks**, and **session restore** with a filterable
  library for each. Sectioned Settings cover homepage, startup, new-tab
  page, search presets, zoom, font size, theme, downloads, and data
  tools such as clear cookies and clear browsing data.
- **First-party extensions**: local folders or `.rune-ext.zip` packages
  with content scripts, page-scoped request rules, toolbar actions, and
  a content hash. A best-effort subset loader translates Chrome
  MV2/MV3 `manifest.json` content scripts only — there is no `chrome.*`
  shim. See the [user guide](docs/user-guide.md#extensions) and the
  [developer doc](crates/extensions/README.md).
- **Windows default-browser candidate**: every start registers Rune
  Browser under HKCU so it appears in Default apps. Windows still
  requires you to pick it there. See
  [Windows default browser](docs/windows-default-browser.md).
- **Single instance**: launching again with an HTTP(S) URL or a local
  HTML file hands that page to the running window as a new tab instead
  of opening a second window.

![A web page in Rune Browser with two tabs and the shield blocked count in the toolbar](docs/screenshots/webpage.png)

## Documentation

- [Getting started](docs/getting-started.md) — download, WebView2
  prerequisite, first steps, and where data is stored.
- [User guide](docs/user-guide.md) — tabs, address bar, find, print,
  bookmarks, history, downloads, settings, extensions, and every
  keyboard shortcut.
- [Privacy and ad blocking](docs/privacy-and-adblock.md) — filter
  lists, the shield, HTTPS-only mode, tracking prevention, and clearing
  cookies or browsing data.
- [Windows default browser](docs/windows-default-browser.md) —
  registration, URL handoff, and how to undo the registration.
- [Troubleshooting](docs/troubleshooting.md) — WebView2, SmartScreen,
  download, and profile problems.
- [Contributing](CONTRIBUTING.md) — local setup, checks, style rules,
  and pull-request guidance.
- [Extension developer doc](crates/extensions/README.md) — manifests,
  match patterns, packaging, and the Chrome subset.
- [Roadmap](ROADMAP.md) and [Changelog](CHANGELOG.md) — what shipped
  and what is planned.

## Limitations

- Windows desktop only. There is no macOS or Linux native engine, and
  Android is not supported on the current Rune pin: `NativeView` is an
  unbacked stub there (re-checked 2026-12-23), so pages cannot be hosted
  on Android yet.
- There is no third-party-cookie policy toggle. WebView2 on the pinned
  bindings exposes cookie CRUD and tracking prevention, not an
  allow/block switch for third-party cookies. Tracking prevention is a
  separate control; see
  [Privacy and ad blocking](docs/privacy-and-adblock.md#tracking-prevention-is-not-a-third-party-cookie-block).
- Chrome extensions load through the content-scripts-only subset
  loader. Background pages, toolbar actions from Chrome manifests, and
  `chrome.*` APIs are not provided.
- The release executable is not code-signed, so Windows SmartScreen may
  show a warning on first run.

## Develop

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/` for live updates.
Struct/state or signature changes rebuild and relaunch.

Verify with:

```sh
rune check
cargo test -p rune-adblock
cargo test -p rune-extensions
cargo test -p engine
cargo test -p app
cargo test -p desktop
```

Releases are cut from a clean `main` with
`.\scripts\release.ps1` (patch bump, changelog, commit, annotated `v*`
tag, push). Pushing the tag starts the GitHub Release workflow, which
publishes `rune-browser-windows-x64.exe`. See
[Contributing](CONTRIBUTING.md) for the full checklist.

Pinned to Rune `dev` revision `668869001c7c`. Update `rune`,
`rune-kit`, and `rune-theme-opencode` together, then run
`rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`

## License

MIT, see `Cargo.toml` (`workspace.package.license`).
