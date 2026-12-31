# Rune extensions

First-party content-script extensions for Rune Browser. A Chrome MV2 / MV3 `manifest.json` can also be installed through a best-effort subset loader that translates `content_scripts` only (see [Chrome MV2 / MV3 subset](#chrome-mv2--mv3-subset)). `chrome.*` APIs, background service workers, and toolbar actions are not provided: WebView2 has no Chrome extension host, and this loader is a manifest translation, not a shim.

## Folder layout

An install folder must contain `rune-extension.json` at its root, plus every JS and CSS file the manifest names. Paths are relative to that folder. `..`, absolute paths, and remote URLs are rejected.

```text
hello-world/
  rune-extension.json
  content.js
```

## Manifest

`rune-extension.json` fields:

- `name` (required)
- `version` (required)
- `permissions` (optional). `storage` and `tabs` stay off until the user enables the extension.
- `content_scripts` (optional). Each entry needs at least one `matches` pattern and a `js` and/or `css` file. `exclude_matches` (optional) suppresses injection on matching pages. `run_at` is `document_start`, `document_end`, or `document_idle` (default). Scripts inject with `ExecuteScript` after navigation.
- `request_rules` (optional). `block` and `allow` are host names such as `ads.example`; a request to the host or a subdomain of it is in scope. Empty `matches` or `<all_urls>` stay global. Patterns are honored in full — scheme, path, and exact host vs `*.` wildcard. Only all-schemes/all-paths wildcard-host patterns (`*://*.example.com/*`) compile to ad-block `$domain=` filters; patterns with a specific scheme, path, or exact host are checked against the full initiator URL at request time. An applicable `allow` wins over an applicable `block`.
- `actions` (optional). Each action needs a `title`, at least one `matches` pattern, and a `js` file. Matching actions appear in the toolbar popup when the extension is enabled. Pressing one runs the JS on the active tab. On Windows they also appear in the WebView2 right-click menu for matching pages; selecting one runs the same JS on that tab.

A manifest needs at least one content script, request rule, or action.

Match patterns use the same host/path form as content scripts: `<all_urls>`, `https://example.com/*`, `https://*.example.com/*`.

## Chrome MV2 / MV3 subset

A folder (or `.rune-ext.zip`) with a Chrome `manifest.json` and no `rune-extension.json` installs through the subset loader. When both manifests exist, `rune-extension.json` wins. Chrome installs start disabled, like first-party ones, and Settings labels them `Chrome MV2` / `Chrome MV3 (content scripts only)`.

Loaded:

- `manifest_version` 2 or 3, `name`, and `version`. A localized `__MSG_name__` name resolves from `_locales/<default_locale>/messages.json`.
- `content_scripts[]`: `matches`, `exclude_matches`, `js`, `css`, and `run_at` (`document_start` / `document_end` / `document_idle`) convert directly. A manifest with no `content_scripts` is rejected.
- Non-host `permissions` (MV2) and `host_permissions` (MV3): host patterns travel with the match patterns and are not stored as API permissions; `storage` carries over and enables the same storage prelude. Other named permissions are recorded for display only.

Not loaded (each present key becomes a load warning shown in Settings): `background`, `action` / `browser_action` / `page_action`, `side_panel`, `declarative_net_request`, `web_accessible_resources`, options pages/UI, `sandbox`, `chrome_url_overrides`, `devtools_page`, `commands`, `content_security_policy`, `native_messaging`, and `update_url` (no auto-update). Unknown `content_scripts` entry keys such as `all_frames`, `match_about_blank`, `world`, and `exclude_globs` are ignored with a warning: scripts run in page context in the top frame only, as all Rune content scripts do. There are no `chrome.*` APIs, so scripts that call them fail in the page; install Chrome extensions only if their content scripts stand alone.

## Package and import

Rune Browser can install a folder or a `.rune-ext.zip`. Settings also export an installed extension as `{id}-{version}.rune-ext.zip`.

Installs come from local paths only: the Settings install field rejects remote URLs. Installing is a two-step action in Settings (Install, then Confirm install) and new extensions always start disabled; flip the switch in Settings to enable one. On install the folder (or the extracted zip staging folder) is copied into `<profile>/extensions/<id>/`, and that installed copy is the source of truth — editing the original folder afterwards has no effect, and removing the extension deletes the profile copy. Per-extension storage lives next to the installed copy as `storage.json` (only written when the `storage` permission is present); **Reset storage** rewrites it as an empty object. Export writes `<profile>/extensions-export/{id}-{version}.rune-ext.zip` and Settings shows the exported path together with the content hash.

The zip stores the manifest at the archive root under its original name — `rune-extension.json` for first-party extensions, `manifest.json` for Chrome subset installs — plus the referenced assets with `/` separators. Import rejects zip-slip names (`../`, absolute paths, drive prefixes) before extraction, then runs the same `load_from_dir` validation as a folder install.

## Content hash

Install and export show a `sha256:<hex>` content hash. The hash covers the manifest (`rune-extension.json`, or `manifest.json` for a Chrome subset install) plus every file named by `content_scripts[].js`, `content_scripts[].css`, and `actions[].js`, read in sorted `/`-normalized path order. Folder installs and zip imports of the same files produce the same hash, so a redistributed zip can be checked against the value Settings displays.

## Examples

In-repo fixtures live under `examples/`: `hello-world`, `hide-element`, `redirect-link`, `request-rules`, `context-actions`, and `chrome-mv3`.
