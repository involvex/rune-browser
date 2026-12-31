# Contributing

Rune Browser is a Windows desktop browser built with
[Rune](https://github.com/anomalyco/rune) and WebView2. This guide
covers local setup, the checks CI runs, style rules, and pull-request
expectations. User documentation lives in
[`README.md`](README.md) and [`docs/`](docs/getting-started.md);
extension authors should also read
[`crates/extensions/README.md`](crates/extensions/README.md).

## Prerequisites

- Windows 10 or 11 (the desktop binary and CI are Windows-only).
- A current stable Rust toolchain (`rustup default stable`, plus the
  MSVC build tools) — the workspace uses edition 2024.
- The Microsoft Edge WebView2 Runtime to actually run the GUI.
- The Rune CLI matching the workspace pin (`rune dev`, `rune check`,
  `rune doctor`). The pin is the `rev` shared by `rune`, `rune-kit`,
  and `rune-theme-opencode` in `Cargo.toml`; `rune check` verifies it.

## Local setup

```powershell
git clone https://github.com/involvex/rune-browser.git
cd rune-browser
rune check
rune dev
```

`rune dev` runs the desktop app with hot reload: edits to
`crates/app/src/view.rs` and `crates/app/src/ui/**/*.rs` (the patch
globs in `rune.toml`) apply live; struct/state or signature changes
rebuild and relaunch. Without the CLI, `cargo build -p desktop` builds
the same binary (`cargo build --release -p desktop --bin rune-browser`
for a release build).

## Verify before pushing

Run the same checks CI runs — `rune check` for pins and `cargo check`,
formatting, Clippy with warnings denied, and the workspace tests:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
rune check
```

Package-scoped runs are faster while iterating:

```powershell
cargo test -p rune-adblock    # ad-block engine (note: -p adblock is ambiguous)
cargo test -p rune-extensions # manifests, matching, bundles, zip packages
cargo test -p engine          # mock engine
cargo test -p app             # headless shell/UI state
cargo test -p desktop         # default-browser registration plan
```

For Markdown changes, format with Prettier without adding it to the
repo manifests, for example
`npx prettier --write README.md CONTRIBUTING.md "docs/*.md" crates/extensions/README.md`
from a scratch environment, and re-check the diff.

## Layout

- `crates/app` — shared UI and state. `view.rs` and `src/ui/**/*.rs`
  are hot-patchable; the rest rebuilds on change.
- `crates/desktop` — thin native binary: WebView2 environment,
  single-instance lock, default-browser registration, download openers.
- `crates/engine` — the `BrowserEngine` trait, `MockEngine`, and the
  Windows WebView2 backend. All COM lives here.
- `crates/adblock` — package `rune-adblock` (lib name `adblock`),
  wrapping `adblock-rust`.
- `crates/extensions` — package `rune-extensions` (lib name
  `extensions`): `rune-extension.json`, the Chrome content-script
  subset loader, packaging, and content hashes.
- `.agents/skills/` — project skills (`rune-ui`, `rune-cli`,
  `rune-kit`); read them before UI or pin work.

## Style rules

- Keep `crates/app`, `crates/desktop`, `crates/adblock`, and
  `crates/extensions` `#![forbid(unsafe_code)]`. COM and unsafe blocks
  stay in `crates/engine` (workspace lints deny undocumented unsafe
  blocks, `dbg!`, and await-holding-lock; warnings fail CI).
- Prefer the semantic colors from `rune_theme_opencode::kit` over raw
  hex in UI code, and pad with `Cx::safe_area()` / `Cx::keyboard_inset()`.
- Keep `rune`, `rune-kit`, and `rune-theme-opencode` on one URL + rev;
  bump them together and run `rune check --pins-only`. Do not vendor
  Rune sources — xtask loads them from the pin.
- New `StoredSettings` fields and top-level profile lists need serde
  defaults plus a legacy-load test (see `crates/app/src/profile.rs`).
- Prefer a shared `CARGO_TARGET_DIR`; do not add `[build] target-dir`
  to `.cargo/config.toml`.
- Desktop must call `App::titlebar` before `run`, and the WebView2
  environment is created on the UI thread before `rune::run` — see
  `AGENTS.md` for the reasons.
- Never write the Windows `UserChoice` registry keys; the desktop app
  registers HKCU candidate keys only and opens Default apps.
- Documentation is written in English. Keep user docs in `docs/` and
  link them from `README.md`; update `AGENTS.md` learned facts when you
  discover a new build/test command or gotcha.

## Pull requests

- Branch from `main`, keep the change focused, and describe what
  changed and why. Include screenshots for UI changes.
- Run the verify block above (at minimum `cargo fmt --all -- --check`,
  Clippy with `-D warnings`, the touched packages' tests, and
  `rune check`) and note the results in the PR.
- Docs-only PRs: run Prettier on the changed Markdown and keep
  screenshots under `docs/screenshots/` when they show app UI.
- Do not commit `target/`, local profiles, downloaded filter lists, or
  signing keys. Release signing secrets never enter the repo.
- Releases are cut by maintainers with `.\scripts\release.ps1` from a
  clean `main`; do not tag or bump versions in feature PRs.
- Do not run `adb install` / `am start` from agent or CI tooling —
  print the commands for a human instead (Android is currently a
  no-go; see `ROADMAP.md`).
