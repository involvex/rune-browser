---
name: rune-cli
description: >-
  Run and keep Rune pins healthy with rune dev, rune check, rune doctor, and
  rune.toml. Use when developing a create-rune-app project, bumping the Rune
  revision, debugging hot reload, or explaining why create-rune-app replaced rune new.
---

# Rune CLI

Upstream `rune-cli` owns the dev loop. This scaffolder (`create-rune-app`) replaces `rune new` for desktop + Android workspaces.

## Commands

```sh
rune dev          # hot patch (dx 0.7.10) or watch-and-restart
rune check        # pins + cargo check
rune doctor       # toolchain / platform prerequisites
```

On Windows, stock `dx` 0.7.10 often falls back to watch-and-restart. Prefer that unless a patched `dx` is available via `RUNE_DX`.

## Pins

`rune`, `rune-kit`, and `rune-theme-opencode` must share one git URL and one `rev`. Cargo treats each pair as a different source.

Current Rune `dev` (after 16 Dec 2026) has no `[patch.crates-io]` section. If the workspace still has one (an older pin or a local checkout), keep every `[patch.crates-io]` entry on that same URL + rev.

When bumping:

1. Change every `rev` together.
2. If that revision's root `Cargo.toml` still has `[patch.crates-io]`, refresh the patch crate list from it; otherwise drop the table.
3. Run `rune check --pins-only`.

## Config

`rune.toml` `[dev]` sets `patch` globs, `features`, and `bin` (desktop package name). The workspace `Cargo.toml` must keep `[features] hot = ["rune/hot"]` and `[profile.rune-hot]`.
