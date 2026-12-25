# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser that can prompt for a save location on each download.

## Title

Rune Browser: ask where to save each download

## Announcement

Rune Browser on Windows can ask where to save each download. Settings General **Ask where to save each file** is off by default. When it is on, each download opens a Save dialog that starts in the downloads folder, or in the system Downloads folder. Canceling the dialog aborts the download. When the switch is off, files save automatically; a repeated name gets a `(1)` suffix. The same build still lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows can ask where to save each download. Turn on Settings General **Ask where to save each file**; canceling the Save dialog aborts that download. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings General has an optional downloads folder and **Ask where to save each file**. The save-as switch persists as `ask_download_save_as` and starts off. When it is on, WebView2 defers `DownloadStarting` and the engine shows a Win32 Save dialog owned by the tab window. The suggested file name is prefilled. The starting folder is the downloads folder when one is set, otherwise the system Downloads folder. Choosing a path saves there. Canceling aborts the download. When the switch is off, a set downloads folder still auto-saves, and a repeated file name gets a `(1)` / `(2)` suffix. Empty downloads folder keeps the system default.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General also covers homepage, new-tab and startup behavior, search presets, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy keeps ad-block and cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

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
