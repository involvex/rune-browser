# Changelog

## [0.1.5] - 2026-12-27

### Features
- feat(browser): add a downloads shelf
- feat(browser): add print
- feat(browser): add find in page

### Docs
- docs(share): draft the downloads shelf announcement
- docs(share): draft the print announcement
- docs(share): draft the find in page announcement
- docs(share): draft the single-instance handoff announcement
- docs(share): draft the clear cookies announcement
- docs(share): draft the tracking-prevention announcement
- docs(share): draft the downloads save-as announcement
- docs(share): draft the default-browser registration announcement

## [Unreleased]

### Features
- feat(browser): add a downloads shelf
- feat(browser): add print
- feat(browser): add find in page

### Docs
- docs(share): draft the downloads shelf announcement
- docs(share): draft the print announcement
- docs(share): draft the find in page announcement
- docs(share): draft the single-instance URL handoff announcement
- docs(share): draft the clear cookies / browsing data announcement
- docs(share): draft the tracking-prevention announcement
- docs(share): draft the downloads save-as announcement
- docs(share): draft the default-browser registration announcement

## [0.1.4] - 2026-12-25

### Features
- feat(desktop): hand default-browser URLs to the running instance

### Docs
- docs(android): re-check NativeView still unbacked on Rune dev

## [0.1.3] - 2026-12-23

### Features
- feat(settings): add tracking-prevention level control
- feat(settings): add clear cookies and browsing data
- feat(settings): add tracking-prevention level control (#17)
- feat(downloads): add a save-as picker for each download
- feat(desktop): register as a Windows default-browser candidate
- feat(settings): ship zoom, HTTPS-only, pop-ups, refresh, export, and downloads dir
- feat(extensions): best-effort MV2/MV3 content-script subset loader
- feat(extensions): honor scheme, path, and exact host in request_rules
- feat(extensions): add native WebView2 context menu actions
- feat(extensions): package, import, and hash .rune-ext.zip
- feat(extensions): page-scoped request rules and popup context actions
- feat(extensions): add declarative request rules and toolbar popup

### Fixes
- fix(clippy): satisfy question_mark lint in engine and app
- fix(deps): bump zip to v9 to resolve critical Dependabot alerts

### Docs
- docs(roadmap): record third-party cookie spike as no-go
- docs: update AGENTS.md learned facts and agent transcript index
- docs(share): refresh SHARE.md against shipped settings and extensions
- docs(android): record NativeView still unbacked on current Rune

### Maintenance
- chore: update cursor continual-learning hook state
- chore: add workspace lints and surface WebView2 navigation errors

### Other
- style: reformat Cargo.toml arrays and feature lists

## [0.1.2] - 2026-12-22

### Features
- feat(desktop): register as a Windows default-browser candidate
- feat(extensions): add first-party content-script extensions
- feat(engine): add WebView2 JS bridge after Android NativeView no-go
- feat(settings): sectioned settings menu with startup, search presets, privacy and data controls
- feat(release): add PowerShell release script and changelog generation

### Docs
- docs: add ROADMAP.md and point AGENTS.md to it
- docs: record third-party cookie spike as no-go on webview2-com 0.39.1
