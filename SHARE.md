# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser with a downloads shelf that can pause, resume, or cancel a file.

## Title

Rune Browser: pause, resume, or cancel a download

## Announcement

Rune Browser on Windows lists recent downloads. Ctrl+J or the toolbar downloads button opens the shelf. An in-progress file can be paused, resumed, or cancelled from its row. Completed files stay in `profile.json` and can be opened or revealed in their folder. A download that was still running or paused when the app quit loads as interrupted. Clear downloads empties the list. Save-as and folder download stay as they are. The same build still opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, hands a later launch URL to the running window, clears cookies from Settings Data, lets you pick a tracking-prevention level, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows lists recent downloads with Ctrl+J. Pause, resume, or cancel a file that is still downloading. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Ctrl+J or the toolbar downloads button opens the downloads shelf. Each row shows the file name, status, and path or URL. An in-progress row offers Pause and Cancel. A paused row offers Resume and Cancel. Cancel leaves the row as Interrupted. Open works for a completed file. Folder reveals the file's directory. The shelf keeps the newest 100 downloads. Completed rows persist in `profile.json`. An in-progress or paused row that is still listed after a restart loads as interrupted. Clear downloads empties the shelf; it does not delete the files on disk.

Downloads still auto-save to the chosen folder, or to the system Downloads folder when that setting is empty. When **Ask where to save each file** is on, each download still opens a Save dialog; cancel aborts.

Ctrl+P still opens the print dialog. Ctrl+F still finds text on the current page.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy covers ad-block, cosmetic hiding, HTTPS-only mode, block pop-ups, and tracking prevention. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog.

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
