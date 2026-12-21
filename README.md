# rune-browser

A light Rune desktop browser with tabbed WebView2 pages, HTML5 video, ad blocking, history, and bookmarks. Settings, open tabs, history, and bookmarks persist in the local app-state folder.

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` and `crates/app/src/ui/` for live updates. Struct/state or signature changes rebuild and relaunch.

## Verify

```sh
rune check
cargo test -p rune-adblock
cargo test -p app
```

## Rune pin

Pinned to Rune `dev` revision `668869001c7c`. Update `rune`, `rune-kit`, `rune-theme-opencode` together, then run `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
