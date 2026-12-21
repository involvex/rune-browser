# rune-browser

A Rune app scaffolded by `create-rune-app` (desktop) using `rune-kit` and the OpenCode theme.

## Develop (desktop)

```sh
rune dev
```

Edit `crates/app/src/view.rs` for live updates. Struct/state or signature changes rebuild and relaunch.

## Verify

```sh
rune check
cargo test -p app
```

## Rune pin

Pinned to Rune `dev` revision `668869001c7c`. Update `rune`, `rune-kit`, `rune-theme-opencode` together, then run `rune check --pins-only`.

## Agent skills

Installed under `.agents/skills/`:

- `rune-ui`
- `rune-cli`
- `rune-kit`
