//! Starts `picket daemon` when the tray app opens and no daemon is running.
//!
//! The daemon is left running when the app quits, so hooks keep working (and keep
//! failing open) whether or not the menu bar app is open.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Starts the daemon in the background unless one already answers on `socket`.
/// Returns the binary it started, or `None` when nothing was needed or possible.
pub fn ensure_daemon(socket: &Path, home: &Path) -> Option<PathBuf> {
    if daemon_running(socket) {
        return None;
    }
    let bin = find_picket()?;
    let logs = home.join("logs");
    create_private_dir(&logs).ok()?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("daemon.log"))
        .ok()?;
    Command::new(&bin)
        .arg("daemon")
        .arg("--socket")
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(log.try_clone().ok()?)
        .stderr(log)
        .spawn()
        .ok()?;
    Some(bin)
}

/// Creates `dir` and any missing parents with owner-only access (0700 on Unix), matching
/// what the daemon expects for `PICKET_HOME`.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

#[cfg(unix)]
fn daemon_running(socket: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(socket).is_ok()
}

#[cfg(not(unix))]
fn daemon_running(_socket: &Path) -> bool {
    false
}

/// `PICKET_BIN`, then the `picket` bundled next to the app's executable (release builds
/// ship it in `Picket.app/Contents/MacOS`, so app and daemon versions match), then
/// `picket` on `PATH`, then the usual install locations. Apps opened from Finder get a
/// minimal `PATH`, so the fallbacks matter.
fn find_picket() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PICKET_BIN").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    if let Some(bundled) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("picket")))
        .filter(|p| p.is_file())
    {
        return Some(bundled);
    }
    let on_path = std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .map(|d| d.join("picket"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let fallbacks = [
        Some(PathBuf::from("/opt/homebrew/bin/picket")),
        Some(PathBuf::from("/usr/local/bin/picket")),
        home.map(|h| h.join(".cargo/bin/picket")),
    ];
    on_path
        .into_iter()
        .chain(fallbacks.into_iter().flatten())
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_do_when_a_daemon_answers() {
        let dir = std::env::temp_dir().join(format!("pk-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("s.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        assert!(daemon_running(&socket));
        assert_eq!(ensure_daemon(&socket, &dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn starts_the_configured_binary_when_none_runs() {
        let dir = std::env::temp_dir().join(format!("pk-launch2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A stand-in binary that records how it was called.
        let fake = dir.join("fake-picket");
        let marker = dir.join("called");
        std::fs::write(
            &fake,
            format!("#!/bin/sh\necho \"$@\" > {}\n", marker.display()),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        // SAFETY: this test is the only code reading PICKET_BIN in this process.
        unsafe { std::env::set_var("PICKET_BIN", &fake) };
        let socket = dir.join("none.sock");
        assert_eq!(ensure_daemon(&socket, &dir), Some(fake));
        for _ in 0..50 {
            if marker.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let args = std::fs::read_to_string(&marker).unwrap();
        assert!(args.starts_with("daemon --socket"));
        assert!(dir.join("logs/daemon.log").exists());
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            std::fs::metadata(dir.join("logs")).unwrap().mode() & 0o777,
            0o700
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
