# Rune extensions

First-party content-script extensions for Rune Browser. Chrome MV2 / MV3 manifests, `chrome.*` APIs, and background service workers are out of scope. WebView2 has no Chrome extension host.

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
- `content_scripts` (optional). Each entry needs at least one `matches` pattern and a `js` and/or `css` file. `run_at` is `document_start`, `document_end`, or `document_idle` (default). Scripts inject with `ExecuteScript` after navigation.
- `request_rules` (optional). `block` and `allow` are host names such as `ads.example`; a request to the host or a subdomain of it is in scope. Empty `matches` or `<all_urls>` stay global. Patterns are honored in full — scheme, path, and exact host vs `*.` wildcard. Only all-schemes/all-paths wildcard-host patterns (`*://*.example.com/*`) compile to ad-block `$domain=` filters; patterns with a specific scheme, path, or exact host are checked against the full initiator URL at request time. An applicable `allow` wins over an applicable `block`.
- `actions` (optional). Each action needs a `title`, at least one `matches` pattern, and a `js` file. Matching actions appear in the toolbar popup when the extension is enabled. Pressing one runs the JS on the active tab. On Windows they also appear in the WebView2 right-click menu for matching pages; selecting one runs the same JS on that tab.

A manifest needs at least one content script, request rule, or action.

Match patterns use the same host/path form as content scripts: `<all_urls>`, `https://example.com/*`, `https://*.example.com/*`.

## Package and import

Rune Browser can install a folder or a `.rune-ext.zip`. Settings also export an installed extension as `{id}-{version}.rune-ext.zip`.

The zip stores `rune-extension.json` at the archive root and the referenced assets with `/` separators. Import rejects zip-slip names (`../`, absolute paths, drive prefixes) before extraction, then runs the same `load_from_dir` validation as a folder install.

## Content hash

Install and export show a `sha256:<hex>` content hash. The hash covers `rune-extension.json` plus every file named by `content_scripts[].js`, `content_scripts[].css`, and `actions[].js`, read in sorted `/`-normalized path order. Folder installs and zip imports of the same files produce the same hash, so a redistributed zip can be checked against the value Settings displays.

## Examples

In-repo fixtures live under `examples/`: `hello-world`, `hide-element`, `redirect-link`, `request-rules`, and `context-actions`.
