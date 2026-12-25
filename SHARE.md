# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Audience

People who want a light Windows desktop browser with a Settings control for WebView2 tracking prevention.

## Title

Rune Browser: pick a tracking-prevention level

## Announcement

Rune Browser on Windows lets you pick a tracking-prevention level. Settings Privacy has None, Basic, Balanced, and Strict. Default Balanced matches WebView2. The choice persists and applies to tabs through `ICoreWebView2Profile3`. Tracking prevention restricts classified trackers. The same build still lists recent downloads with Ctrl+J, opens the print dialog with Ctrl+P, finds text on the current page with Ctrl+F, asks where to save each file when that switch is on, registers as a Windows default-browser candidate, and installs first-party extensions from a local folder or a `.rune-ext.zip`. Try a tagged GitHub Release or `rune dev` from the repo.

## Short

Rune Browser on Windows lets you pick tracking prevention: None, Basic, Balanced, or Strict. Settings Privacy defaults to Balanced, matching WebView2. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings Privacy has a Tracking prevention control with None, Basic, Balanced, and Strict. The level persists as `tracking_prevention_level`. Missing profile values load as Balanced. The engine applies `ICoreWebView2Profile3::SetPreferredTrackingPreventionLevel` when you change the level and when a tab binds. Tracking prevention restricts classified trackers and leaves a third-party-cookie policy unset on this WebView2 pin. Ad-block and cosmetic hiding stay on the same Privacy page.

Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions. General covers homepage, new-tab and startup behavior, search presets, an optional downloads folder, Ask where to save each file, and Windows default-browser registration. Appearance keeps System / Light / Dark, default zoom from 50% to 200%, and font-size presets. Privacy also covers HTTPS-only mode and block pop-ups. Data can clear history, bookmarks, cookies, or browsing data. Advanced refreshes filter lists. Extensions install from a local folder or `.rune-ext.zip`. Ctrl+F opens find in page. Ctrl+P opens the print dialog. Ctrl+J opens the downloads shelf.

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
