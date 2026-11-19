//! Local IPC for Picket: newline-delimited JSON [`Message`]s over a Unix domain
//! socket (`spec/protocol.md` §1). Windows named pipes are a stub in v0.1.

use std::path::PathBuf;

pub use picket_protocol::Message;

// Reserved for the Windows named-pipe transport (later); the Unix side uses tokio directly.
use interprocess as _;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Connection, ConnectionReader, ConnectionWriter, Listener};

#[cfg(not(unix))]
mod stub;
#[cfg(not(unix))]
pub use stub::{Connection, ConnectionReader, ConnectionWriter, Listener};

/// Socket file name inside `PICKET_HOME`.
pub const SOCKET_NAME: &str = "picket.sock";

/// Longest socket path the OS accepts, in bytes (`sun_path` minus the NUL; macOS is the
/// smallest of the supported systems).
pub const MAX_SOCKET_PATH_BYTES: usize = 103;

/// Fails with a readable `InvalidInput` error when `path` is too long for a Unix socket.
pub fn check_socket_path(path: &std::path::Path) -> std::io::Result<()> {
    let len = path.as_os_str().len();
    if len > MAX_SOCKET_PATH_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "socket path {} is {len} bytes, but the system allows at most \
                 {MAX_SOCKET_PATH_BYTES}; set PICKET_HOME or --socket to a shorter path",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// `PICKET_SOCKET`, else `$PICKET_HOME/picket.sock`, else `~/.picket/picket.sock`.
pub fn default_socket_path() -> PathBuf {
    if let Some(p) = non_empty_env("PICKET_SOCKET") {
        return PathBuf::from(p);
    }
    picket_home().join(SOCKET_NAME)
}

/// `PICKET_HOME`, else `~/.picket`.
pub fn picket_home() -> PathBuf {
    if let Some(p) = non_empty_env("PICKET_HOME") {
        return PathBuf::from(p);
    }
    let home = non_empty_env("HOME")
        .or_else(|| non_empty_env("USERPROFILE"))
        .unwrap_or_else(|| ".".into());
    PathBuf::from(home).join(".picket")
}

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_socket_paths_get_a_readable_error() {
        assert!(check_socket_path(std::path::Path::new("/Users/me/.picket/picket.sock")).is_ok());
        let long = std::path::PathBuf::from(format!("/tmp/{}/picket.sock", "x".repeat(100)));
        let err = check_socket_path(&long).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("PICKET_HOME"));
    }
}
