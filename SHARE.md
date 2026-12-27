# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser that can print the current page.

## Title

Rune Browser: print the current page

## Announcement

Rune Browser on Windows prints the current page. Ctrl+P opens the WebView2 browser print dialog. Older WebView2 runtimes skip print and show an engine error. The same build still finds text on the current page with Ctrl+F, hands a later launch URL to the running window, clears cookies from Settings Data, lists recent downloads with Ctrl+J, lets you pick a tracking-prevention level, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows opens the print dialog with Ctrl+P. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Ctrl+P opens the print dialog for the active tab. The engine uses WebView2 `ICoreWebView2_16::ShowPrintUI` with the browser print dialog. Opening print again while that dialog is already showing does nothing extra. Older runtimes that lack that print API skip the dialog and surface an engine error.

Ctrl+F still finds text on the current page. A later launch with an HTTP(S), `file://`, or local HTML URL still opens in the running window.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy covers ad-block, cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+J opens the downloads shelf.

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
