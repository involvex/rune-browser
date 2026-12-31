# Windows default browser

Rune Browser can appear in Windows Default apps and receive
`http://`, `https://`, and local HTML file launches — but Windows
decides who the default browser is, and the final pick is always
yours.

## Why Rune Browser only registers as a candidate

Windows protects the default-browser choice with UserChoice hashes:
an app that writes the `UserChoice` keys directly produces a choice
Windows ignores or repairs. Rune Browser therefore never writes
`UserChoice`. Instead, each start registers the per-user (HKCU) keys
that make the app a candidate in Settings, and shows a status in
Settings → General → **Default browser**:

- **Not registered** — the candidate keys are missing (normally only
  before the first run finishes registering).
- **Registered** — Rune Browser appears in Default apps, but Windows
  still uses another browser. This is the state after a normal first
  launch.
- **Default** — the `http` or `https` UserChoice ProgId already points
  to Rune Browser because you picked it in Settings.

## What is registered

On every desktop start, the app writes these HKCU values for the
current executable path (moving the `.exe` updates them on the next
start):

- ProgId `RuneBrowserURL` under `Software\Classes`, with the
  `URL Protocol` marker and an open command of
  `"<exe>" "%1"`.
- `Software\Clients\StartMenuInternet\RuneBrowser` with the display
  name **Rune Browser**, its icon, and capabilities declaring the
  `http` and `https` URL associations plus `.htm`, `.html`, `.shtml`,
  `.xht`, and `.xhtml` file associations, all pointing at the
  `RuneBrowserURL` ProgId.
- A `Rune Browser` value under `Software\RegisteredApplications`
  pointing at those capabilities, which is what lists the app in
  Default apps.

## Make Rune Browser the default

1. Launch `rune-browser-windows-x64.exe` once from its final location
   so registration uses that path.
2. Open Settings (gear button) → General → **Default browser** and
   click **Open Windows default apps**. This opens
   `ms-settings:defaultapps?registeredAppUser=Rune%20Browser`.
3. Pick **Rune Browser** for HTTP and HTTPS (and for HTML file types,
   if Windows offers them).

![Settings General scrolled to the Default browser section showing the registered status and the Open Windows default apps button](screenshots/settings-default-browser.png)

## How launches are handed to the app

When another app, Explorer, or the shell opens a link with Rune
Browser, Windows starts the executable with the URL (or file path) as
an argument:

- `http://`, `https://`, and `file://` arguments open in a new tab.
- A local `.htm`/`.html`/`.shtml`/`.xht`/`.xhtml` path (or any existing
  local file path) is converted to a `file://` URL and opened.
- Arguments starting with `-` are ignored; the first usable URL wins.
- If a Rune Browser window is already running, the new process writes
  the URL to `handoff\*.url` in the profile folder and exits; the
  running window opens a tab for it. A launch with no URL is a focus
  ping. See [Getting started](getting-started.md#one-window-at-a-time).

## Undo the registration

Two levels:

- **Use a different default browser again:** open Default apps (the
  Settings button above works) and pick your previous browser for HTTP
  and HTTPS. Rune Browser stays listed as a candidate.
- **Remove the candidate registration entirely:** quit Rune Browser,
  delete the executable if you are uninstalling, then remove the HKCU
  keys in PowerShell:

  ```powershell
  Remove-Item 'HKCU:\Software\Classes\RuneBrowserURL' -Recurse
  Remove-Item 'HKCU:\Software\Clients\StartMenuInternet\RuneBrowser' -Recurse
  Remove-ItemProperty 'HKCU:\Software\RegisteredApplications' -Name 'Rune Browser'
  ```

  Note that registration runs at every start: if the executable still
  exists and is launched again, the keys come back pointing at its
  current path. Deleting the `.exe` (and optionally the profile folder
  in `%LOCALAPPDATA%\rune-browser`) completes the uninstall.
