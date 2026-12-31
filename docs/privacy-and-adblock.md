# Privacy and ad blocking

Rune Browser blocks ads and known trackers by default, keeps browsing
data in a local profile folder, and has no telemetry or analytics
reporting in its own code. Network requests happen for the pages you
open, the search engine you pick, filter-list downloads, and content
scripts of extensions you explicitly enable.

![Privacy settings: ad blocking and cosmetic hiding on, HTTPS-only and pop-up blocking off, tracking prevention set to Balanced](screenshots/settings-privacy.png)

## Filter lists

Blocking always starts from a small built-in starter rule set, then
adds your subscribed lists:

- **EasyList** and **EasyPrivacy** are subscribed by default and are
  downloaded into `%LOCALAPPDATA%\rune-browser\adblock\` on first
  desktop start and on refresh. If the download fails, the cached copy
  (or the starter rules) keeps working and the error is shown next to
  the list in Settings → Advanced.
- **Custom lists:** paste any `http://` or `https://` list URL in
  Settings → Advanced → **Add a custom list URL**. Up to 24 custom
  lists are kept. Each list has an enable switch; built-in lists can
  be disabled but not removed, custom lists can be removed with `×`.
- **Auto-refresh interval** (Manual, Daily, Weekly, Monthly) controls
  background refreshes; **Refresh lists** forces one immediately. The
  default is Manual. The status line under the interval shows the
  outcome.

## The shield and per-site pauses

The shield button in the toolbar shows the blocked-request count for
the active tab. Its popover has two switches:

- **Block ads and trackers** — the global on/off switch (the same
  switch as Settings → Privacy). Turning it off allows everything,
  including cosmetic hiding.
- **Pause on this site** — pauses blocking for the current host and
  its subdomains. Paused hosts are listed in Settings → Privacy →
  Paused sites; remove one there to resume blocking. Pausing also
  disables cosmetic hiding on that host.

## Cosmetic hiding

With **Hide cosmetic ads** on (Settings → Privacy), element-hiding CSS
from the filter lists is injected when a document is created, before
page scripts run. It respects the same global switch and per-site
pauses as network blocking.

## HTTPS-only mode

With **HTTPS-only mode** on, typed `http://` addresses are upgraded to
`https://`, and link-click navigations to plain HTTP on non-local hosts
are cancelled instead of loading. Local hosts stay on HTTP:
`localhost`, `127.0.0.1`, `::1`, and `*.local`.

## Pop-up blocking

With **Block pop-ups** on, pages cannot open new windows without a
click. Links with `target="_blank"` are treated as user-initiated and
still open a tab.

## Tracking prevention is not a third-party-cookie block

Settings → Privacy → **Tracking prevention** sets the WebView2 profile
level: None, Basic, Balanced (default), or Strict. The level restricts
requests to classified trackers; it applies on the setter and whenever
a tab binds.

Tracking prevention is **not** a third-party-cookie policy. On the
pinned `webview2-com` 0.39.1 bindings, the WebView2 cookie manager
only offers cookie CRUD operations (create, read, update, delete) —
there is no API to block third-party cookies per site, and that was
verified as a no-go for this release. Do not read the tracking
prevention level (or the clear-cookies buttons below) as a
third-party-cookie switch.

## Clearing cookies and browsing data

Settings → Data has two distinct, two-step actions (press once, then
confirm; Cancel backs out):

- **Clear cookies** deletes all cookies for this profile — first-party
  and third-party — and signs you out of sites. It combines the cookie
  manager's DeleteAllCookies with a COOKIES browsing-data clear.
- **Clear browsing data** does the cookies clear plus disk cache, DOM
  and site storage, WebView2 download history, saved autofill data,
  saved passwords, WebView2 browsing history, and service workers.

Both wipe first-party cookies too; neither is a third-party-cookie
policy. If no tab WebView is bound yet when you confirm, the clear is
applied as soon as one binds.

## Profile export and import

Settings → Data → **Export profile** writes the profile as pretty
`profile.json` (settings, session tabs, history, bookmarks, downloads,
filter-list subscriptions, and extension metadata). Cookies and site
storage live in the separate WebView2 user-data folder and are **not**
in the export. **Import profile** is also two-step and restores the
same fields; extension files are not copied by an import — reinstall
extensions from their folders or zips afterwards.

## Extensions and privacy

Content scripts run in the page context of matching sites and can read
and change those pages. Extensions start disabled, install only from
local folders/zips, have no remote auto-update, and only get a
`storage.json` store when they declare the `storage` permission.
`request_rules` let an extension block or allow requests for matching
pages. Treat installing an extension as trusting its code. Details for
extension authors are in the
[extension developer doc](../crates/extensions/README.md).
