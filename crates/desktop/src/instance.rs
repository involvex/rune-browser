//! Single-instance lock and URL handoff for default-browser launches.
//!
//! The first desktop process holds `instance.lock` in the profile folder.
//! A later process writes the launch URL into `handoff/` and exits so the
//! running window can open it.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::Waker;

const LOCK_NAME: &str = "instance.lock";
const HANDOFF_DIR: &str = "handoff";
const WATCH_INTERVAL: Duration = Duration::from_millis(150);
static HANDOFF_SEQ: AtomicU64 = AtomicU64::new(1);

/// Outcome of claiming the desktop instance lock.
pub enum Claim {
    /// This process owns the lock and should run the UI.
    Primary(PrimaryInstance),
    /// Another process already owns the lock. The caller should exit.
    Secondary,
}

/// Live primary instance. Dropping it releases the lock and stops the watcher.
pub struct PrimaryInstance {
    _lock: File,
    dir: PathBuf,
    rx: Option<Receiver<Option<String>>>,
    tx: Sender<Option<String>>,
    stop: Arc<AtomicBool>,
    watch: Option<JoinHandle<()>>,
}

impl PrimaryInstance {
    /// Channel of URLs handed off by later processes. `None` is a focus-only ping.
    pub fn take_receiver(&mut self) -> Option<Receiver<Option<String>>> {
        self.rx.take()
    }

    /// Start a background poll that drains handoff files and wakes the UI.
    pub fn start_watch(&mut self, waker: Waker) {
        if self.watch.is_some() {
            return;
        }
        let dir = self.dir.clone();
        let tx = self.tx.clone();
        let stop = Arc::clone(&self.stop);
        self.watch = Some(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(WATCH_INTERVAL);
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let items = drain_handoffs(&dir);
                if items.is_empty() {
                    continue;
                }
                for item in items {
                    if tx.send(item).is_err() {
                        return;
                    }
                }
                waker();
            }
        }));
    }
}

impl Drop for PrimaryInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.watch.take()
            && handle.join().is_err()
        {
            // The watcher thread panicked; the lock still drops with this guard.
        }
    }
}

/// Claim the profile lock, or hand `launch_url` to the running instance.
pub fn claim(profile_dir: &Path, launch_url: Option<&str>) -> Result<Claim, String> {
    fs::create_dir_all(profile_dir).map_err(|err| err.to_string())?;
    let lock_path = profile_dir.join(LOCK_NAME);
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|err| err.to_string())?;
    match lock.try_lock() {
        Ok(()) => {
            let (tx, rx) = mpsc::channel();
            for item in drain_handoffs(profile_dir) {
                if tx.send(item).is_err() {
                    break;
                }
            }
            Ok(Claim::Primary(PrimaryInstance {
                _lock: lock,
                dir: profile_dir.to_path_buf(),
                rx: Some(rx),
                tx,
                stop: Arc::new(AtomicBool::new(false)),
                watch: None,
            }))
        }
        Err(TryLockError::WouldBlock) => {
            write_handoff(profile_dir, launch_url)?;
            Ok(Claim::Secondary)
        }
        Err(TryLockError::Error(err)) => Err(err.to_string()),
    }
}

fn write_handoff(profile_dir: &Path, launch_url: Option<&str>) -> Result<(), String> {
    let dir = profile_dir.join(HANDOFF_DIR);
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let seq = HANDOFF_SEQ.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = format!("{stamp}-{}-{seq}", std::process::id());
    let tmp = dir.join(format!("{name}.tmp"));
    let dest = dir.join(format!("{name}.url"));
    let payload = launch_url.unwrap_or("").trim();
    {
        let mut file = File::create(&tmp).map_err(|err| err.to_string())?;
        file.write_all(payload.as_bytes())
            .map_err(|err| err.to_string())?;
        file.sync_all().map_err(|err| err.to_string())?;
    }
    fs::rename(&tmp, &dest).map_err(|err| {
        if fs::remove_file(&tmp).is_err() {
            // The temp file is leftover; the next drain ignores `.tmp` names.
        }
        err.to_string()
    })?;
    Ok(())
}

fn drain_handoffs(profile_dir: &Path) -> Vec<Option<String>> {
    let dir = profile_dir.join(HANDOFF_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("url"))
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let payload = fs::read_to_string(&path).unwrap_or_default();
        if fs::remove_file(&path).is_err() {
            continue;
        }
        let trimmed = payload.trim();
        if trimmed.is_empty() {
            out.push(None);
        } else {
            out.push(Some(trimmed.to_string()));
        }
    }
    out
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_profile() -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rune-browser-instance-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp profile");
        dir
    }

    #[test]
    fn second_claim_hands_url_to_primary() {
        let dir = temp_profile();
        let mut primary = match claim(&dir, None).expect("primary") {
            Claim::Primary(primary) => primary,
            Claim::Secondary => panic!("first claim should own the lock"),
        };
        match claim(&dir, Some("https://handoff.example/from-second")).expect("secondary") {
            Claim::Secondary => {}
            Claim::Primary(_) => panic!("second claim should hand off"),
        }
        let leftover = drain_handoffs(&dir);
        assert_eq!(
            leftover,
            vec![Some("https://handoff.example/from-second".into())]
        );
        let rx = primary.take_receiver().expect("receiver");
        assert!(rx.try_recv().is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leftover_handoff_is_queued_when_primary_starts() {
        let dir = temp_profile();
        write_handoff(&dir, Some("https://handoff.example/queued")).expect("write");
        let mut primary = match claim(&dir, None).expect("primary") {
            Claim::Primary(primary) => primary,
            Claim::Secondary => panic!("claim"),
        };
        let rx = primary.take_receiver().expect("receiver");
        assert_eq!(
            rx.try_recv().expect("queued"),
            Some("https://handoff.example/queued".into())
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_handoff_is_a_focus_ping() {
        let dir = temp_profile();
        let primary = match claim(&dir, None).expect("primary") {
            Claim::Primary(primary) => primary,
            Claim::Secondary => panic!("claim"),
        };
        match claim(&dir, None).expect("secondary") {
            Claim::Secondary => {}
            Claim::Primary(_) => panic!("second claim should hand off"),
        }
        assert_eq!(drain_handoffs(&dir), vec![None]);
        drop(primary);
        let _ = fs::remove_dir_all(&dir);
    }
}
