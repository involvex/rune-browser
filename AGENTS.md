# AGENTS.md

## Commands

- `rune dev` — desktop hot reload / watch-and-restart
- `rune check` — verify pins and `cargo check`
- `cargo test -p app` — headless shell tests

## Layout

- `crates/app` — shared UI (`view.rs` is hot-patchable)
- `crates/desktop` — thin native binary
- `.agents/skills` — project agent skills

## Conventions

- Keep `rune`, `rune-kit`, and `rune-theme-opencode` on one URL + rev.
- Prefer `rune_theme_opencode::kit` semantic colors over raw hex.
- Pad with `Cx::safe_area()` and `Cx::keyboard_inset()`.

## Gotchas

- Do not vendor Rune Kotlin sources; xtask loads them from the workspace Rune pin (git URL+rev or path).
- Do not run `adb install` / `am start` from agents; print the commands instead.
- Prefer shared `CARGO_TARGET_DIR`; avoid `[build] target-dir` in `.cargo/config.toml`.
- Project skill `rune-ui` is the native UI skill; it is not the personal OpenCode ui-outline skill.

## Current work

- Fresh scaffold from create-rune-app.

## Skills

- `.agents/skills/rune-ui/SKILL.md`
- `.agents/skills/rune-cli/SKILL.md`
- `.agents/skills/rune-kit/SKILL.md`

## Learned preferences

## Learned workspace facts
