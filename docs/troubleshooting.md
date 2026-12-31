# Troubleshooting

Common Windows, WebView2, and runtime problems, in the order they
usually appear. Error text from the engine also shows as a banner at
the top of the window, and Settings sections show their own status or
error lines.

## Windows SmartScreen blocks the download

Release executables are not code-signed, so downloading
`rune-browser-windows-x64.exe` from a browser can trigger SmartScreen
("Windows protected your PC"). Only continue if the file came from the
official
[GitHub release page](https://github.com/involvex/rune-browser/releases/tag/v0.1.5):
compare the file's SHA-256 with the digest shown for the release asset
on that page (for v0.1.5,
`sha256:f4b933590bc9171c00e0e17cf6dece3de9a2be1767f3d4e9e68df14096689e5e`):

```powershell
Get-FileHash .\rune-browser-windows-x64.exe -Algorithm SHA256
```

Then choose **More info → Run anyway** in the SmartScreen prompt.

## The app will not start, or exits immediately

- **Another copy is already running.** Rune Browser is single-instance:
  a second launch hands its URL to the running window and exits with
  code 0. Look for the existing window (check the taskbar/Alt+Tab)
  instead of launching again. The first process holds
  `%LOCALAPPDATA%\rune-browser\instance.lock`; the lock is released
  when that process exits, even if the empty lock file remains.
- **WebView2 is missing.** The window chrome may appear but pages fail
  with an engine error. Install the Evergreen Runtime from Microsoft's
  [WebView2 download page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)
  and restart the app. Check what is installed with:

  ```powershell
  (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}').pv
  ```

- **The profile folder is not writable.** The profile lives in
  `%LOCALAPPDATA%\rune-browser` (see
  [Getting started](getting-started.md#where-data-lives)). If a
  security tool or a roaming-profile problem blocks writes there, the
  app falls back to an in-memory profile for that session and nothing
  persists. Fix the folder permissions, then restart.

## Pages are blank or an engine error banner appears

Usually a missing or outdated WebView2 Runtime (check the version as
above and update it), or a page that failed to load for network
reasons. Reload with the toolbar button; if only one site fails, try
it in another browser to separate a site outage from a local problem.
Pausing ad blocking for the site (shield popover) rules out a filter
false positive.

## Find and print do nothing

Find in page and the print dialog need newer WebView2 interfaces
(Find and Print UI). On older runtimes both actions are skipped
silently by design. Updating the WebView2 Runtime to a current version
restores them; no app setting changes this.

## A shortcut does not react

Shortcuts go to the browser chrome. While a page field (or the WebView
content) has focus, some keystrokes stay with the page. Click the
address bar or the toolbar, then try the shortcut again. `Ctrl+L` is
the reliable way back to the address bar. See the
[shortcut table](user-guide.md#keyboard-shortcuts).

## A site broke after blocking started

Open the shield popover for the tab and switch **Pause on this site**
on, or turn off **Block ads and trackers** globally in Settings →
Privacy. To resume later, remove the host from Paused sites in
Settings → Privacy. If a custom filter list is the cause, disable or
remove it under Settings → Advanced and click **Refresh lists**.

## Downloads: paused after a restart, or "Interrupted"

By design, downloads that were in progress or paused when the app
closed are stored as **Interrupted** and cannot be resumed after a
restart — only the live WebView2 download operation can pause and
resume. Download the file again. Related behaviours:

- Cancelling the **Ask where to save each file** dialog aborts that
  download; it is not saved in the background.
- With save-as off and no downloads folder configured, files go to the
  system Downloads folder; a name clash gets a ` (1)` suffix rather
  than overwriting.
- The downloads shelf only lists files recorded by this profile; the
  WebView2 download history is a separate store cleared by
  **Clear browsing data**.

## Rune Browser is not listed in Default apps

Launch the executable once from the location you will keep it in —
registration writes the **current** exe path at every start — then use
Settings → General → **Open Windows default apps**. If you moved the
`.exe` afterwards, launch it from the new location once so the
registration follows. See
[Windows default browser](windows-default-browser.md).

## Corrupted or stale profile

`profile.json` in `%LOCALAPPDATA%\rune-browser` holds settings, tabs,
history, and bookmarks. Before editing or resetting anything, back the
folder up. To recover from a profile file the app can no longer read:

1. Quit Rune Browser.
2. Rename `profile.json` to `profile.json.bak` (the app then starts
   with defaults on the next launch).
3. Relaunch and re-apply settings, or import an exported profile from
   Settings → Data → **Import profile**.

Extension metadata lives in the same file, but installed extension
files live under `extensions\<id>\` and are not restored by a profile
import — reinstall them from their folders or zips. Cookies are not in
`profile.json` at all; they live in the `webview2\` user-data folder.
**Clear cookies** in Settings → Data is the supported way to remove
them.

## Still stuck

Open an issue at
<https://github.com/involvex/rune-browser/issues> with the Windows
version, the WebView2 Runtime version (command above), the Rune
Browser version from Settings → Advanced → About, and the exact error
text shown in the app.
