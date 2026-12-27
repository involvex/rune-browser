# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser that can find text on the current page.

## Title

Rune Browser: find text on the current page

## Announcement

Rune Browser on Windows finds text on the current page. Ctrl+F or the toolbar search button opens a find bar. Type a query to highlight matches, then Enter or F3 for the next match and Shift+F3 for the previous one. Escape closes find. Older WebView2 runtimes skip find and show an engine error. The same build still hands a later launch URL to the running window, clears cookies from Settings Data, lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, lets you pick a tracking-prevention level, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows finds text on the current page with Ctrl+F. Enter or F3 steps matches. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Ctrl+F or the toolbar search button opens a find bar under the address row. The engine uses WebView2 `ICoreWebView2_28::Find` with the default find dialog suppressed. The bar shows the match count and the active match. Enter or F3 moves to the next match. Shift+F3 moves to the previous match. Escape or the close button stops find and clears highlights. Older runtimes that lack that Find API skip the search and surface an engine error.

A later launch with an HTTP(S), `file://`, or local HTML URL still opens in the running window. Settings Data still clears cookies and browsing data.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy covers ad-block, cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

Download a Windows x64 binary from GitHub Releases, or run `rune dev` in this repo. Profile data stays in `%LOCALAPPDATA%\rune-browser`.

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
