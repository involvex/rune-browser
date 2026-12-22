# Share draft (unposted)

Do not post this from the repo. Use it when asking the person to share a Windows desktop build.

## Title

Rune Browser: extension request rules, toolbar popup, and content scripts

## Short

Rune Browser on Windows now installs first-party extensions from a local folder. Enabled extensions can inject content scripts and apply block/allow host rules through the ad blocker. A toolbar popup lists extensions and toggles. Try a tagged GitHub Release or `rune dev` from the repo.

## Longer

Rune Browser is a light desktop browser built with Rune and WebView2. Settings split into General, Appearance, Privacy, Data, Advanced, and Extensions.

Extensions use `rune-extension.json`. Content scripts still match pages and inject JS/CSS after navigation. `request_rules` add block and allow host lists that compile into extra ad-block filters. Install from a local folder, confirm the warning, then enable the extension from Settings or the toolbar popup. In-repo examples: hello-world, hide-element, redirect-link, and request-rules under `crates/extensions/examples/`.

General covers homepage, whether a new tab opens blank or on the homepage, whether startup restores tabs or opens the homepage, and DuckDuckGo / Google / Bing / Brave / custom search templates. Custom templates must be `http` or `https` and include `{}` for the query. Appearance keeps System / Light / Dark. Privacy keeps ad-block and cosmetic hiding, and lists sites paused from the shield so they can be unpaused. Data can clear history, clear bookmarks, or reset settings after a confirm click. Advanced still refreshes EasyList / EasyPrivacy and custom filter lists, and shows the app version.

Download a Windows x64 binary from GitHub Releases, or run `rune dev` in this repo. Profile data stays in `%LOCALAPPDATA%\rune-browser`.

## Links

- Repo: https://github.com/involvex/rune-browser
- Releases: https://github.com/involvex/rune-browser/releases
