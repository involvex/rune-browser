# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser that reuses one window when another app opens an HTTP(S) link.

## Title

Rune Browser: downloads shelf with Open and Folder

## Announcement

Rune Browser on Windows now lists recent downloads in the app. Open a finished file or reveal its folder from the shelf, or press Ctrl+J. Save-as and the downloads folder setting stay as they are. The same build still opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, hands a second launch URL to the running window, registers as a default-browser candidate, clears cookies and browsing data from Settings Data, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows now installs first-party extensions from a folder or `.rune-ext.zip`, shows a content hash, and can export the package again. Enabled extensions can inject content scripts, apply block/allow request rules, and run toolbar or right-click actions on matching pages. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions.

Extensions use `rune-extension.json`. Content scripts still match pages and inject JS/CSS after navigation. `request_rules` add block and allow host lists that compile into extra ad-block filters; empty matches stay global, and matches honor scheme, path, and exact vs wildcard host. Manifest `actions` show in the toolbar popup and the WebView2 right-click menu when the current tab matches, and run their JS with the same storage prelude as content scripts. A Chrome MV2/MV3 `manifest.json` folder or `.rune-ext.zip` also installs, loading its content scripts only: background workers, toolbar actions, and `chrome.*` APIs are not loaded, and Settings lists anything that was ignored. Install from a local folder or `.rune-ext.zip`, confirm the warning, then enable the extension from Settings or the toolbar popup. Settings list the `sha256:` hash of the manifest plus referenced assets, and Export writes `{id}-{version}.rune-ext.zip`. In-repo examples: hello-world, hide-element, redirect-link, request-rules, context-actions, and chrome-mv3 under `crates/extensions/examples/`. Manifest details: `crates/extensions/README.md`.

General covers homepage, whether a new tab opens the new-tab page or the homepage, whether startup restores tabs or opens the homepage, DuckDuckGo / Google / Bing / Brave / custom search templates, an optional downloads folder, Ask where to save each file, and default-browser registration. When save-as is off, a set downloads folder still auto-saves with a `(1)` suffix for repeated names. Windows does not let the app set itself as the default; pick Rune Browser in Default apps after it registers. Custom templates must be `http` or `https` and include `{}` for the query. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy keeps ad-block and cosmetic hiding, HTTPS-only mode, block pop-ups, tracking prevention (None / Basic / Balanced / Strict), and lists sites paused from the shield so they can be unpaused. Data can clear history, bookmarks, cookies, or browsing data, reset settings, or import a profile after a confirm click, and can export `profile.json`. Clear cookies and clear browsing data both delete first-party cookies; they are not a third-party-cookie toggle. Advanced still refreshes EasyList / EasyPrivacy and custom filter lists, can auto-refresh those lists on a Manual / Daily / Weekly / Monthly interval, and shows the app version.

Download a Windows x64 binary from GitHub Releases, or run `rune dev` in this repo. Profile data stays in `%LOCALAPPDATA%\rune-browser`. If Rune Browser is already open, a later launch with an HTTP(S) URL opens that URL in the running window. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

## Free channels (pick one)

- GitHub README / Discussions / release notes
- Relevant Discord or forum (no spam)
- Personal social post (human posts this)

## Do not

- Paid ads, boosts, or new SaaS accounts
- Cold-message strangers at scale

## Links

- Repo: https://github.com/involvex/rune-browser
- Releases: https://github.com/involvex/rune-browser/releases
