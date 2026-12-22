//! Per-user Windows default-browser candidate registration.
//!
//! Windows 10/11 UserChoice hashes block writing the default handler.
//! This module registers ProgId, StartMenuInternet, and capabilities keys
//! under HKCU so Rune Browser appears in Default apps. The user still picks
//! the default in Windows Settings.

use std::path::Path;

pub const DISPLAY_NAME: &str = "Rune Browser";
pub const CANONICAL_NAME: &str = "RuneBrowser";
pub const PROGID: &str = "RuneBrowserURL";
pub const DESCRIPTION: &str =
    "A light Windows desktop browser with tabs, ad blocking, and first-party extensions.";

const URL_SCHEMES: &[&str] = &["http", "https"];
const FILE_EXTS: &[&str] = &[".htm", ".html", ".shtml", ".xht", ".xhtml"];

/// One HKCU string value in the registration plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegSz {
    pub path: String,
    pub name: String,
    pub value: String,
}

/// HKCU keys and values written for a given executable path.
pub fn registration_plan(exe: &Path) -> Result<Vec<RegSz>, String> {
    let exe = exe
        .to_str()
        .ok_or_else(|| "executable path is not valid UTF-8".to_string())?;
    if exe.is_empty() {
        return Err("executable path is empty".into());
    }
    let icon = format!("\"{exe}\",0");
    let open_command = format!("\"{exe}\" \"%1\"");
    let capabilities = format!(r"Software\Clients\StartMenuInternet\{CANONICAL_NAME}\Capabilities");
    let mut entries = vec![
        sz(
            &format!(r"Software\Classes\{PROGID}"),
            "",
            "Rune Browser HTML Document",
        ),
        sz(&format!(r"Software\Classes\{PROGID}"), "URL Protocol", ""),
        sz(
            &format!(r"Software\Classes\{PROGID}\DefaultIcon"),
            "",
            &icon,
        ),
        sz(
            &format!(r"Software\Classes\{PROGID}\shell\open\command"),
            "",
            &open_command,
        ),
        sz(
            &format!(r"Software\Clients\StartMenuInternet\{CANONICAL_NAME}"),
            "",
            DISPLAY_NAME,
        ),
        sz(
            &format!(r"Software\Clients\StartMenuInternet\{CANONICAL_NAME}\DefaultIcon"),
            "",
            &icon,
        ),
        sz(
            &format!(r"Software\Clients\StartMenuInternet\{CANONICAL_NAME}\shell\open\command"),
            "",
            &format!("\"{exe}\""),
        ),
        sz(&capabilities, "ApplicationName", DISPLAY_NAME),
        sz(&capabilities, "ApplicationIcon", &icon),
        sz(&capabilities, "ApplicationDescription", DESCRIPTION),
        sz(
            &format!(r"{capabilities}\Startmenu"),
            "StartMenuInternet",
            CANONICAL_NAME,
        ),
        sz(
            r"Software\RegisteredApplications",
            DISPLAY_NAME,
            &capabilities,
        ),
    ];
    for scheme in URL_SCHEMES {
        entries.push(sz(
            &format!(r"{capabilities}\URLAssociations"),
            scheme,
            PROGID,
        ));
    }
    for ext in FILE_EXTS {
        entries.push(sz(
            &format!(r"{capabilities}\FileAssociations"),
            ext,
            PROGID,
        ));
    }
    Ok(entries)
}

fn sz(path: &str, name: &str, value: &str) -> RegSz {
    RegSz {
        path: path.to_string(),
        name: name.to_string(),
        value: value.to_string(),
    }
}

/// `ms-settings` URI that opens Default apps, targeting this app on Windows 11.
pub fn default_apps_settings_uri() -> String {
    format!(
        "ms-settings:defaultapps?registeredAppUser={}",
        percent_encode_query(DISPLAY_NAME)
    )
}

fn percent_encode_query(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(windows)]
pub fn register_current_exe() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    register_exe(&exe)
}

#[cfg(windows)]
pub fn register_exe(exe: &Path) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for entry in registration_plan(exe)? {
        let (key, _) = hkcu
            .create_subkey(&entry.path)
            .map_err(|err| format!("{}: {err}", entry.path))?;
        key.set_value(&entry.name, &entry.value)
            .map_err(|err| format!("{}\\{}: {err}", entry.path, entry.name))?;
    }
    engine::notify_shell_assoc_changed();
    Ok(())
}

#[cfg(windows)]
pub fn current_status() -> rune_browser::DefaultBrowserStatus {
    if is_default_handler() {
        rune_browser::DefaultBrowserStatus::Default
    } else if is_registered() {
        rune_browser::DefaultBrowserStatus::Registered
    } else {
        rune_browser::DefaultBrowserStatus::NotRegistered
    }
}

#[cfg(windows)]
fn is_registered() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Software\RegisteredApplications")
        .ok()
        .and_then(|key| key.get_value::<String, _>(DISPLAY_NAME).ok())
        .is_some()
}

#[cfg(windows)]
fn is_default_handler() -> bool {
    ["https", "http"].into_iter().any(protocol_uses_our_progid)
}

#[cfg(windows)]
fn protocol_uses_our_progid(scheme: &str) -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = format!(
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"
    );
    hkcu.open_subkey(path)
        .ok()
        .and_then(|key| key.get_value::<String, _>("ProgId").ok())
        .is_some_and(|prog_id| prog_id == PROGID)
}

#[cfg(windows)]
pub fn open_default_apps_settings() -> Result<(), String> {
    let uri = default_apps_settings_uri();
    std::process::Command::new("explorer")
        .arg(&uri)
        .spawn()
        .map(|_| ())
        .or_else(|_| {
            std::process::Command::new("cmd")
                .args(["/C", "start", "", &uri])
                .spawn()
                .map(|_| ())
        })
        .map_err(|err| err.to_string())
}

#[cfg(not(windows))]
pub fn register_current_exe() -> Result<(), String> {
    Err("default-browser registration is Windows-only".into())
}

#[cfg(not(windows))]
pub fn current_status() -> rune_browser::DefaultBrowserStatus {
    rune_browser::DefaultBrowserStatus::Unavailable
}

#[cfg(not(windows))]
pub fn open_default_apps_settings() -> Result<(), String> {
    Err("default-browser settings are Windows-only".into())
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn registration_plan_covers_browser_candidate_keys() {
        let exe = PathBuf::from(r"C:\Program Files\Rune\rune-browser.exe");
        let plan = registration_plan(&exe).expect("plan");
        assert!(plan.iter().any(|entry| {
            entry.path == r"Software\Classes\RuneBrowserURL\shell\open\command"
                && entry.value == r#""C:\Program Files\Rune\rune-browser.exe" "%1""#
        }));
        assert!(plan.iter().any(|entry| {
            entry.path == r"Software\RegisteredApplications"
                && entry.name == DISPLAY_NAME
                && entry.value == r"Software\Clients\StartMenuInternet\RuneBrowser\Capabilities"
        }));
        assert!(plan.iter().any(|entry| {
            entry.path.ends_with(r"\URLAssociations")
                && entry.name == "https"
                && entry.value == PROGID
        }));
        assert!(
            plan.iter().any(|entry| {
                entry.path.ends_with(r"\FileAssociations") && entry.name == ".html"
            })
        );
        assert!(plan.iter().any(|entry| {
            entry.path == r"Software\Classes\RuneBrowserURL" && entry.name == "URL Protocol"
        }));
        assert!(
            !plan
                .iter()
                .any(|entry| entry.path.to_ascii_lowercase().contains("userchoice"))
        );
    }

    #[test]
    fn default_apps_uri_escapes_display_name() {
        assert_eq!(
            default_apps_settings_uri(),
            "ms-settings:defaultapps?registeredAppUser=Rune%20Browser"
        );
    }
}
