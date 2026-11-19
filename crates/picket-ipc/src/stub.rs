//! Non-Unix stub (Windows named pipes come later). Every call returns `Unsupported`.

use std::io;
use std::path::Path;

use picket_protocol::Message;

fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "Picket IPC is not supported on this platform in v0.1",
    )
}

/// Stub listener.
pub struct Listener(());

impl Listener {
    /// Always `Unsupported`.
    pub fn bind(_path: &Path) -> io::Result<Listener> {
        Err(unsupported())
    }
    /// Always `Unsupported`.
    pub async fn accept(&self) -> io::Result<Connection> {
        Err(unsupported())
    }
    /// The (unbound) path.
    pub fn path(&self) -> &Path {
        Path::new("")
    }
}

/// Stub connection.
pub struct Connection(());

impl Connection {
    /// Always `Unsupported`.
    pub async fn connect(_path: &Path) -> io::Result<Connection> {
        Err(unsupported())
    }
    /// Always `Unsupported`.
    pub async fn send(&mut self, _msg: &Message) -> io::Result<()> {
        Err(unsupported())
    }
    /// Always `Unsupported`.
    pub async fn recv(&mut self) -> io::Result<Option<Message>> {
        Err(unsupported())
    }
    /// Splits into halves.
    pub fn into_split(self) -> (ConnectionReader, ConnectionWriter) {
        (ConnectionReader(()), ConnectionWriter(()))
    }
}

/// Stub receiving half.
pub struct ConnectionReader(());

impl ConnectionReader {
    /// Always `Unsupported`.
    pub async fn recv(&mut self) -> io::Result<Option<Message>> {
        Err(unsupported())
    }
}

/// Stub sending half.
pub struct ConnectionWriter(());

impl ConnectionWriter {
    /// Always `Unsupported`.
    pub async fn send(&mut self, _msg: &Message) -> io::Result<()> {
        Err(unsupported())
    }
}
