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
