# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser that keeps one running window for later URL launches.

## Title

Rune Browser: later launches open in the running window

## Announcement

Rune Browser on Windows keeps one running window. A later launch writes its URL into the profile `handoff/` folder and exits, then the open window opens HTTP(S), `file://`, and local HTML paths in a tab. Other payloads stay ignored. A later launch with no URL pings the running instance. The first process holds `instance.lock` in `%LOCALAPPDATA%\rune-browser`. The same build still clears cookies from Settings Data, lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, lets you pick a tracking-prevention level, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows hands a later launch URL to the running window. HTTP(S), `file://`, and local HTML paths open in a tab. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. The first desktop process holds `instance.lock` in the profile folder. A later process writes the launch URL into `handoff/` and exits. The running window drains those files, opens HTTP(S), `file://`, and local HTML paths in a tab, and ignores other payloads such as `javascript:` URLs. A blank new tab takes the URL; otherwise the window opens another tab. A later launch with no URL writes an empty handoff as a ping.

This handoff pairs with Windows default-browser registration. Settings General still opens Default apps so you can pick Rune Browser. Command-line URLs on the first launch still open after session restore.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy covers ad-block, cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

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
