# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser with Settings actions that clear cookies and browsing data.

## Title

Rune Browser: clear cookies and browsing data from Settings

## Announcement

Rune Browser on Windows can clear cookies and broader browsing data from Settings Data. **Clear cookies** and **Clear browsing data** each ask for a second confirm. Cookies wipe first-party and third-party cookies for this profile and can sign you out of sites. Browsing data also removes cache, site storage, download history, autofill, passwords, WebView2 browsing history, and service workers. The same build still lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, lets you pick a tracking-prevention level, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows clears cookies or broader browsing data from Settings Data. Both actions ask for a second confirm and wipe first-party cookies. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings Data has **Clear cookies** and **Clear browsing data**. Each button asks for a confirm before it runs. **Clear cookies** uses WebView2 `DeleteAllCookies` and `ClearBrowsingData` for cookies, covering first-party and third-party cookies for this profile. **Clear browsing data** also clears cache, site storage, download history, autofill, passwords, WebView2 browsing history, and service workers. Status text after the clear notes that sites may sign you out.

These Data actions delete stored cookies for this profile. Tracking prevention stays a separate Privacy control with None, Basic, Balanced, and Strict. Clear history and Clear bookmarks stay as separate Data actions.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy covers ad-block, cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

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
