# Getting started

This guide covers downloading Rune Browser for Windows, the one runtime
prerequisite, first steps, and where your data lives.

## Download and run

1. Open the
   [v0.1.5 release page](https://github.com/involvex/rune-browser/releases/tag/v0.1.5).
2. Download `rune-browser-windows-x64.exe` (about 56 MB). There is no
   installer and no separate runtime bundle; the executable is the whole
   app.
3. Double-click the file. You can keep it anywhere (for example your
   Downloads folder or Desktop) — it does not need to be installed.

If Windows SmartScreen says it protected your PC, the file is unsigned.
Confirm the download came from the release page above, then choose
**More info → Run anyway**. See
[Troubleshooting](troubleshooting.md#windows-smartscreen-blocks-the-download)
for how to verify the file hash.

## WebView2 prerequisite

Rune Browser renders pages with the Microsoft Edge WebView2 Runtime,
the same engine Edge embeds. On a typical Windows 10/11 PC it is
already installed (this documentation was verified against WebView2
Runtime 159.0.4402.78). If pages stay blank or the app shows an engine
error at startup, install the Evergreen Runtime from Microsoft's
[WebView2 download page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)
and restart Rune Browser.

Older runtimes degrade gracefully instead of failing outright:

- Find in page needs a runtime with the WebView2 Find interface;
  print needs the print-ui interface; tracking prevention needs the
  profile interface. On an older runtime those actions are skipped.
  Updating the runtime restores them.

## First steps

- **Open a page.** Type in the address bar and press Enter. A host name
  such as `example.com` opens over HTTPS, `localhost` and `127.0.0.1`
  stay on HTTP, and anything else is treated as a search with your
  chosen search engine (DuckDuckGo by default).
- **Open more tabs.** Use the `+` button in the tab strip or `Ctrl+T`.
  The new-tab page offers starter cards (MDN, YouTube, Big Buck Bunny)
  and shows whether ad blocking is on.
- **Bookmark a page.** Click the star in the toolbar or press `Ctrl+D`.
- **Find text.** Press `Ctrl+F`. **Print** with `Ctrl+P`, and open the
  **downloads shelf** with `Ctrl+J`. The full
  [User guide](user-guide.md) lists every shortcut.
- **Tune Settings.** Click the gear button in the toolbar. Sections are
  General, Appearance, Privacy, Data, Advanced, and Extensions.
  Settings are saved automatically.

On the first desktop start, Rune Browser also:

- downloads the enabled filter lists (EasyList and EasyPrivacy) into
  its local cache in the background — the built-in starter rules apply
  until the lists arrive — and
- registers itself as a Windows default-browser candidate so you can
  pick it in Default apps. Registration alone does not change your
  default browser; see
  [Windows default browser](windows-default-browser.md).

## One window at a time

Rune Browser runs as a single instance. Starting the executable again
— for example by double-clicking a desktop shortcut, or by launching
`rune-browser-windows-x64.exe https://example.com` from a terminal —
hands the URL to the already-running window, which opens it in a new
tab, and the second process exits. A launch with no URL simply focuses
the running window. Under the hood the first process holds
`instance.lock` in the profile folder and later processes write
`handoff/*.url` files that the running window drains.

## Where data lives

Everything persistent sits in one profile folder,
`%LOCALAPPDATA%\rune-browser` on Windows:

| Path                        | Contents                                                                                                |
| --------------------------- | ------------------------------------------------------------------------------------------------------- |
| `profile.json`              | Settings, open tabs, history, bookmarks, downloads list, filter-list subscriptions, extension metadata. |
| `adblock\*.txt`             | Cached filter lists (EasyList, EasyPrivacy, custom lists).                                              |
| `webview2\`                 | The WebView2 user-data folder for this profile (cookies, cache, site storage).                          |
| `extensions\<id>\`          | The installed copy of each extension, plus its `storage.json`.                                          |
| `extensions-export\`        | `.rune-ext.zip` files created by Export in Settings.                                                    |
| `instance.lock`, `handoff\` | Single-instance lock and pending launch URLs (see above).                                               |

Deleting the executable removes the app; deleting the profile folder
additionally removes all settings and browsing data. The HKCU
default-browser registration is removed separately — see
[Undo the registration](windows-default-browser.md#undo-the-registration).

## Next steps

- [User guide](user-guide.md) — tabs, library panes, downloads,
  shortcuts, and extensions.
- [Privacy and ad blocking](privacy-and-adblock.md) — what blocking
  does, and what it does not do.
- [Troubleshooting](troubleshooting.md) — when something does not work.
