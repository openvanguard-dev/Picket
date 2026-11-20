//! Unix domain socket transport on tokio.

use std::io;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use picket_protocol::{MAX_LINE_BYTES, Message, decode_line, encode_line};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};

/// A bound daemon socket. Dropping it removes the socket file (if it is still ours).
pub struct Listener {
    inner: UnixListener,
    path: PathBuf,
    ino: u64,
}

impl Listener {
    /// Creates the parent dir (0700), removes a stale socket file, binds, sets the socket to 0600.
    ///
    /// Fails with `AddrInUse` if another process is accepting on `path`, and with
    /// `AlreadyExists` if `path` is something other than a socket. An existing
    /// parent directory is left as is (it may be shared, like `/tmp`).
    pub fn bind(path: &Path) -> io::Result<Listener> {
        // The socket is first bound under a longer temporary name; check that one.
        crate::check_socket_path(&temp_name(path))?;
        if let Some(dir) = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty() && !d.exists())
        {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        remove_stale(path)?;

        // Bind under a temporary name, restrict it, then rename into place, so the
        // socket is never reachable with looser permissions.
        let tmp = temp_name(path);
        let _ = std::fs::remove_file(&tmp);
        let inner = UnixListener::bind(&tmp)?;
        let finish = || -> io::Result<u64> {
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
            std::fs::rename(&tmp, path)?;
            Ok(std::fs::symlink_metadata(path)?.ino())
        };
        match finish() {
            Ok(ino) => Ok(Listener {
                inner,
                path: path.to_path_buf(),
                ino,
            }),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// Waits for the next client.
    ///
    /// Fails with `PermissionDenied` (and drops the connection) when the client runs as
    /// another user. The socket mode already prevents that; this is defence in depth for
    /// sockets placed in shared directories.
    pub async fn accept(&self) -> io::Result<Connection> {
        let (stream, _) = self.inner.accept().await?;
        check_same_user(&stream, "client")?;
        Ok(Connection::from_stream(stream))
    }

    /// The socket path this listener is bound to.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let ours = std::fs::symlink_metadata(&self.path)
            .map(|m| m.ino() == self.ino)
            .unwrap_or(false);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Errors unless the process at the other end of `stream` has our effective user id.
fn check_same_user(stream: &UnixStream, peer: &str) -> io::Result<()> {
    let theirs = stream.peer_cred()?.uid();
    // SAFETY: geteuid has no preconditions and cannot fail.
    let ours = unsafe { libc::geteuid() };
    if theirs == ours {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing {peer} running as uid {theirs} (expected {ours})"),
        ))
    }
}

fn temp_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

fn remove_stale(path: &Path) -> io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if !meta.file_type().is_socket() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} exists and is not a socket", path.display()),
        ));
    }
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            format!("a daemon is already listening on {}", path.display()),
        ));
    }
    std::fs::remove_file(path)
}

/// One client/daemon connection carrying NDJSON messages.
pub struct Connection {
    reader: ConnectionReader,
    writer: ConnectionWriter,
}

impl Connection {
    /// Connects to a daemon socket. Fails immediately if nothing is listening.
    ///
    /// Fails with `PermissionDenied` when the process listening on `path` runs as another
    /// user, so prompts never go to (or answers come from) someone else's daemon.
    pub async fn connect(path: &Path) -> io::Result<Connection> {
        crate::check_socket_path(path)?;
        let stream = UnixStream::connect(path).await?;
        check_same_user(&stream, "daemon")?;
        Ok(Self::from_stream(stream))
    }

    fn from_stream(stream: UnixStream) -> Connection {
        let (r, w) = stream.into_split();
        Connection {
            reader: ConnectionReader {
                inner: BufReader::new(r),
                buf: Vec::new(),
            },
            writer: ConnectionWriter { inner: w },
        }
    }

    /// Sends one message. Messages over 1 MiB fail with `InvalidInput`.
    pub async fn send(&mut self, msg: &Message) -> io::Result<()> {
        self.writer.send(msg).await
    }

    /// Ok(None) on clean EOF. Invalid lines produce io::ErrorKind::InvalidData.
    pub async fn recv(&mut self) -> io::Result<Option<Message>> {
        self.reader.recv().await
    }

    /// Splits into independently usable halves.
    pub fn into_split(self) -> (ConnectionReader, ConnectionWriter) {
        (self.reader, self.writer)
    }
}

/// Receiving half of a [`Connection`].
pub struct ConnectionReader {
    inner: BufReader<OwnedReadHalf>,
    buf: Vec<u8>,
}

impl ConnectionReader {
    /// Ok(None) on clean EOF. Invalid or oversized lines produce `InvalidData`;
    /// the stream stays usable after such an error.
    pub async fn recv(&mut self) -> io::Result<Option<Message>> {
        loop {
            if !read_line_limited(&mut self.inner, &mut self.buf, MAX_LINE_BYTES).await? {
                return Ok(None);
            }
            let line = std::str::from_utf8(&self.buf)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            if line.trim().is_empty() {
                continue;
            }
            return decode_line(line)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
        }
    }
}

/// Sending half of a [`Connection`].
pub struct ConnectionWriter {
    inner: OwnedWriteHalf,
}

impl ConnectionWriter {
    /// Sends one message. Messages over 1 MiB fail with `InvalidInput`.
    pub async fn send(&mut self, msg: &Message) -> io::Result<()> {
        let line = encode_line(msg);
        if line.len() > MAX_LINE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("message is {} bytes, limit is {MAX_LINE_BYTES}", line.len()),
            ));
        }
        self.inner.write_all(line.as_bytes()).await?;
        self.inner.flush().await
    }
}

/// Reads one `\n`-terminated line (without the newline) into `buf`.
/// Returns false on EOF before any byte. A line longer than `limit` is consumed
/// entirely and reported as `InvalidData`.
async fn read_line_limited<R: AsyncBufRead + Unpin>(
    r: &mut R,
    buf: &mut Vec<u8>,
    limit: usize,
) -> io::Result<bool> {
    buf.clear();
    let mut seen_any = false;
    let mut overflow = false;
    loop {
        let avail = r.fill_buf().await?;
        if avail.is_empty() {
            if !seen_any {
                return Ok(false);
            }
            break;
        }
        seen_any = true;
        let (chunk, used, done) = match avail.iter().position(|&b| b == b'\n') {
            Some(i) => (&avail[..i], i + 1, true),
            None => (avail, avail.len(), false),
        };
        if !overflow {
            if buf.len() + chunk.len() > limit {
                overflow = true;
                buf.clear();
            } else {
                buf.extend_from_slice(chunk);
            }
        }
        r.consume(used);
        if done {
            break;
        }
    }
    if overflow {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("message line exceeds {limit} bytes"),
        ));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use picket_protocol::{ClientInfo, PROTOCOL, Role};
    use tokio::io::AsyncWriteExt;

    fn short_tmp() -> tempfile::TempDir {
        // macOS caps socket paths at 104 bytes; the default temp dir is long.
        tempfile::Builder::new()
            .prefix("pk")
            .tempdir_in("/tmp")
            .unwrap()
    }

    fn hello() -> Message {
        Message::Hello {
            protocol: PROTOCOL.into(),
            role: Role::Ctl,
            client: ClientInfo {
                name: "t".into(),
                version: "0".into(),
            },
        }
    }

    #[tokio::test]
    async fn peers_running_as_us_are_accepted() {
        let (a, b) = UnixStream::pair().unwrap();
        check_same_user(&a, "client").unwrap();
        check_same_user(&b, "daemon").unwrap();
    }

    #[tokio::test]
    async fn round_trip_and_modes() {
        let dir = short_tmp();
        let home = dir.path().join("home");
        let sock = home.join("s.sock");
        let listener = Listener::bind(&sock).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&sock), 0o600);
        assert_eq!(mode(&home), 0o700);

        let server = tokio::spawn(async move {
            let mut c = listener.accept().await.unwrap();
            let m = c.recv().await.unwrap().unwrap();
            c.send(&m).await.unwrap();
            assert!(c.recv().await.unwrap().is_none());
            listener
        });
        let mut c = Connection::connect(&sock).await.unwrap();
        c.send(&hello()).await.unwrap();
        assert_eq!(c.recv().await.unwrap().unwrap(), hello());
        drop(c);
        let listener = server.await.unwrap();
        drop(listener);
        assert!(!sock.exists(), "socket removed on drop");
    }

    #[tokio::test]
    async fn stale_socket_removed_live_socket_kept() {
        let dir = short_tmp();
        let sock = dir.path().join("s.sock");
        // A stale socket: bound by a std listener that is then dropped (file stays).
        drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
        assert!(sock.exists());
        let l = Listener::bind(&sock).unwrap();
        let err = Listener::bind(&sock).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
        drop(l);

        std::fs::write(&sock, b"not a socket").unwrap();
        let err = Listener::bind(&sock).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    }

    #[tokio::test]
    async fn connect_missing_fails_fast() {
        let dir = short_tmp();
        let t = std::time::Instant::now();
        assert!(Connection::connect(&dir.path().join("none")).await.is_err());
        assert!(t.elapsed().as_millis() < 50);
    }

    #[tokio::test]
    async fn invalid_and_oversized_lines() {
        let dir = short_tmp();
        let sock = dir.path().join("s.sock");
        let listener = Listener::bind(&sock).unwrap();
        let client = tokio::spawn(async move {
            let mut s = UnixStream::connect(&sock).await.unwrap();
            s.write_all(b"{\"type\":\"teleport\"}\n").await.unwrap();
            let big = vec![b'x'; MAX_LINE_BYTES + 10];
            s.write_all(&big).await.unwrap();
            s.write_all(b"\n\n{\"type\":\"list\"}\n").await.unwrap();
        });
        let mut c = listener.accept().await.unwrap();
        let e = c.recv().await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        let e = c.recv().await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert_eq!(c.recv().await.unwrap(), Some(Message::List));
        assert_eq!(c.recv().await.unwrap(), None);
        client.await.unwrap();
    }

    #[tokio::test]
    async fn send_rejects_oversized() {
        let dir = short_tmp();
        let sock = dir.path().join("s.sock");
        let _l = Listener::bind(&sock).unwrap();
        let mut c = Connection::connect(&sock).await.unwrap();
        let msg = Message::Error {
            code: picket_protocol::ErrorCode::Internal,
            message: "x".repeat(MAX_LINE_BYTES),
            request_id: None,
        };
        let e = c.send(&msg).await.unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
    }

    #[tokio::test]
    async fn split_halves() {
        let dir = short_tmp();
        let sock = dir.path().join("s.sock");
        let listener = Listener::bind(&sock).unwrap();
        let c = Connection::connect(&sock).await.unwrap();
        let s = listener.accept().await.unwrap();
        let (mut r, _w) = s.into_split();
        let (_r2, mut w2) = c.into_split();
        w2.send(&Message::Subscribe).await.unwrap();
        assert_eq!(r.recv().await.unwrap(), Some(Message::Subscribe));
    }
}
