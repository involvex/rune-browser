# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser listed in Default apps so HTTP and HTTPS links can open there.

## Title

Rune Browser: register as a Windows default-browser candidate

## Announcement

Rune Browser on Windows registers as a default-browser candidate for HTTP, HTTPS, and local HTML files. Settings General shows registration status and opens Default apps so you can pick Rune Browser. Windows keeps the default-browser choice with the user. After it is the default, a later launch with an HTTP(S) URL opens that URL in the running window. The same build still lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, clears cookies and browsing data from Settings Data, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows registers as a default-browser candidate. Settings General shows the status and opens Default apps so you can pick Rune Browser for HTTP and HTTPS. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. On first desktop launch it writes per-user ProgId, StartMenuInternet, and capabilities keys so the app appears in Default apps as **Rune Browser**. HTTP and HTTPS, plus `.htm` / `.html` / `.shtml` / `.xht` / `.xhtml`, map to that candidate. Settings General reports whether the app is registered and whether Windows currently uses it for HTTP or HTTPS, then **Open Windows default apps** launches `ms-settings:defaultapps`. You pick the default in Windows Settings. Command-line HTTP(S) URLs and local HTML paths open after session restore. If Rune Browser is already open, a later launch with an HTTP(S) URL opens that URL in the running window.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General also covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, and Ask where to save each file. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy keeps ad-block and cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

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
