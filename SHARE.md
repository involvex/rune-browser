# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Title

Rune Browser Settings: startup, search presets, paused sites, and data tools

## Short

Rune Browser on Windows now has sectioned Settings: homepage, restore-tabs or homepage startup, search-engine presets, theme, ad-block privacy, two-step data clears, and filter lists. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings used to be one flat pane. They now split into General, Appearance, Privacy, Data, and Advanced.

General covers homepage, whether a new tab opens blank or on the homepage, whether startup restores tabs or opens the homepage, and DuckDuckGo / Google / Bing / Brave / custom search templates. Custom templates must be `http` or `https` and include `{}` for the query. Appearance keeps System / Light / Dark. Privacy keeps ad-block and cosmetic hiding, and lists sites paused from the shield so they can be unpaused. Data can clear history, clear bookmarks, or reset settings after a confirm click. Advanced still refreshes EasyList / EasyPrivacy and custom filter lists, and shows the app version.

Download a Windows x64 binary from GitHub Releases, or run `rune dev` in this repo. Profile data stays in `%LOCALAPPDATA%\rune-browser`.

## Links

- Repo: https://github.com/involvex/rune-browser
- Releases: https://github.com/involvex/rune-browser/releases
