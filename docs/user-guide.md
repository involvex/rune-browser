# User guide

Everything you can do in the Rune Browser window, in the order you are
likely to need it. Shortcuts are `Ctrl` combinations on Windows.

![Find in page highlighting CSS matches on a web page](screenshots/find-in-page.png)

## Tabs

- Open a tab with the `+` button at the right of the tab strip or
  `Ctrl+T`. A new tab shows the new-tab page (or your homepage, if you
  set **New tab** to **Homepage** in Settings → General).
- Switch tabs by clicking a tab. Close the active tab with its `×`
  button or `Ctrl+W`.
- The new-tab page has starter cards for MDN, YouTube, and a Big Buck
  Bunny MP4 stream, plus an indicator for whether ad blocking is on.
- Open tabs are restored on the next start unless **On startup** is set
  to **Homepage** (Settings → General).

## Address bar and navigation

Type in the address bar and press Enter:

- A full `http://`, `https://`, or `file://` URL opens as typed.
- A host name such as `example.com` opens over HTTPS; `localhost` and
  `127.0.0.1` open over HTTP.
- Anything else is a search using the preset search engine
  (DuckDuckGo, Google, Bing, or Brave) or your custom `{}` template
  (Settings → General → Search engine).

The left-hand toolbar buttons go **Back** and **Forward**, and reload
or stop the current page while it loads. The padlock icon appears for
HTTPS addresses. `Ctrl+L` focuses the address bar and selects its text.

## Find in page

Press `Ctrl+F` or click the search icon in the toolbar. Type to search
the page: the bar shows the active match and the total (for example
`1/6`). Press Enter or `F3` for the next match, `Shift+F3` for the
previous one, and use the arrow buttons in the bar for the same. Close
the bar with its `×` button or the toolbar search icon. On very old
WebView2 runtimes find is unavailable; updating the runtime restores
it (see [Troubleshooting](troubleshooting.md#find-and-print-do-nothing)).

## Printing

Press `Ctrl+P` to open the WebView2 print dialog for the active tab,
with the system printers (including **Microsoft Print to PDF**) and
page settings. Cancel leaves the page untouched. Print needs a
current WebView2 runtime; older runtimes skip it silently.

## Bookmarks

Click the star in the toolbar or press `Ctrl+D` to bookmark the active
page; press it again to remove the bookmark. Open the list with the
ribbon button or `Ctrl+Shift+B`. In the Bookmarks pane you can filter
by title or URL, click an entry to open it, and remove entries with
the `×` button. The star is only enabled for real pages (not new-tab
or blank pages).

## History

Click the clock button or press `Ctrl+H`. The History pane lists
visited pages newest first, with a filter box; click an entry to open
it. **Clear history** in the pane header clears the list immediately.
Settings → Data → **Clear history** asks for a second confirmation
button first. History keeps at most the most recent 1,000 entries.

## Downloads

Click the downloads button or press `Ctrl+J` to open the downloads
shelf. Each row shows the file name, its status, and where it was
saved:

- **Downloading** rows offer **Pause** and **Cancel**.
- **Paused** rows offer **Resume** and **Cancel**. Pausing is real:
  the download stops and can continue later in the same session.
- **Completed** rows offer **Open** (launch the file) and **Folder**
  (reveal it in Explorer).
- **Interrupted** rows are downloads that did not finish — including
  in-progress or paused downloads left over from a previous session.
  A restart cannot resume them; download the file again.
- **Clear downloads** in the pane header forgets the list (it does not
  delete the files).

Where downloads go is configured in Settings → General:

- With **Downloads folder** empty, files save to the system Downloads
  folder automatically. A repeated file name gets a ` (1)`, ` (2)`
  suffix instead of overwriting.
- With **Ask where to save each file** on, every download opens a Save
  dialog starting in your downloads folder (or the system default);
  Cancelling the dialog aborts that download.
- Completed downloads persist in `profile.json` (the 100 most recent);
  this is separate from Settings → Data → **Clear browsing data**,
  which also clears the WebView2 download history.

![A paused download in the downloads shelf with Resume and Cancel buttons](screenshots/downloads-paused.png)

## Settings

Click the gear button for Settings. **Back to browsing** (bottom of
the pane) returns to the current page; the footer History and
Bookmarks buttons jump to those panes.

- **General** — homepage, new-tab behaviour, startup behaviour
  (restore tabs or homepage), search preset and custom search URL,
  downloads folder and save-as choice, and the Default browser status
  with a button that opens Windows Default apps.
- **Appearance** — theme (System, Light, Dark), default zoom
  (50%–200%), and page font size.
- **Privacy** — ad blocking and cosmetic hiding switches, HTTPS-only
  mode, pop-up blocking, tracking-prevention level, and the list of
  sites where blocking is paused. See
  [Privacy and ad blocking](privacy-and-adblock.md).
- **Data** — two-step actions to clear history, bookmarks, cookies,
  and browsing data, reset settings, and export/import `profile.json`.
- **Advanced** — filter lists with auto-refresh interval, and the
  About line with the app version.
- **Extensions** — install, enable, export, reset storage for, and
  remove extensions.

The wordmark button labelled **Open settings** in the shield popover
also jumps straight here.

## The shield

The shield button shows how many requests were blocked on the active
tab. Clicking it opens a popover with the global blocking switch, a
**Pause on this site** switch for the current host, and a link to
Settings. Paused sites are listed under Settings → Privacy, where you
can resume blocking.

## Extensions

Extensions are local content-script packages, installed from a folder
or a `.rune-ext.zip` file — never from a remote URL. To install one:

1. Open Settings → Extensions.
2. Paste or type the local folder or zip path.
3. Click **Install extension**, then confirm with the red
   **Confirm install** button.

Installed extensions start **disabled**. Enable one with its switch.
The extension's files are copied into `%LOCALAPPDATA%\rune-browser\extensions\<id>\`
and that copy is what runs, so editing the original folder afterwards
has no effect; removing the extension deletes the copy. Each entry
shows its version, permissions, rule/action summary, a `sha256:`
content hash, and its origin (Rune, Chrome MV2, or Chrome MV3).

Extensions can inject content scripts into matching pages, block or
allow requests with `request_rules`, and add toolbar actions (also in
the WebView2 right-click menu) and read/write their own `storage.json`
when they hold the `storage` permission. **Reset storage** clears that
file; **Export .rune-ext.zip** writes
`%LOCALAPPDATA%\rune-browser\extensions-export\<id>-<version>.rune-ext.zip`.
There is no auto-update and no `chrome.*` API surface; Chrome
MV2/MV3 packages load their content scripts only. Scripts run in the
page with full page privileges, so only install extensions you trust.

![An enabled Hello World extension in Settings with its sha256 content hash](screenshots/extensions.png)

Developers: see the [extension developer doc](../crates/extensions/README.md)
and the examples under `crates/extensions/examples/`.

## Keyboard shortcuts

| Shortcut          | Action                                                   |
| ----------------- | -------------------------------------------------------- |
| `Ctrl+T`          | New tab                                                  |
| `Ctrl+W`          | Close active tab                                         |
| `Ctrl+L`          | Focus the address bar                                    |
| `Ctrl+F`          | Find in page                                             |
| `F3` / `Shift+F3` | Next / previous find match (while the find bar is open)  |
| `Ctrl+R` or `F5`  | Reload, or stop loading while a page loads               |
| `Ctrl+P`          | Print the active tab                                     |
| `Alt+Left`        | Back                                                     |
| `Alt+Right`       | Forward                                                  |
| `Ctrl+D`          | Bookmark the active page (toggle)                        |
| `Ctrl+H`          | Toggle the history pane                                  |
| `Ctrl+Shift+B`    | Toggle the bookmarks pane                                |
| `Ctrl+J`          | Toggle the downloads shelf                               |
| `Esc`             | Close the find bar, popovers, or pane (depends on focus) |

If a shortcut does not react while typing in a page field, click the
address bar or toolbar first and try again.
