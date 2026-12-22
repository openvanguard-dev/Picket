//! The real [`DaemonClient`]: talks to `picket daemon` over `picket-ipc` as a `ui` client.
//!
//! One background task owns the connection. It says `hello` (role `ui`), subscribes, keeps
//! a mirror of `{sessions, pending}` for [`DaemonClient::snapshot`], re-broadcasts every
//! daemon → UI message, and sends `response`s queued by [`DaemonClient::respond`]. When the
//! daemon goes away it reports offline, fails queued answers, and reconnects with backoff;
//! the daemon's fresh `snapshot` after re-subscribing resyncs the UI.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use picket_ipc::Connection;
use picket_protocol::{
    ClientInfo, Decision, ErrorCode, Message, PROTOCOL, Role, SessionState, is_compatible,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::daemon::{BoxFuture, DaemonClient, Snapshot};

const OFFLINE: &str = "Picket is offline. Start it with `picket daemon`.";
const FIRST_RETRY: Duration = Duration::from_millis(500);
const MAX_RETRY: Duration = Duration::from_secs(5);

type Reply = oneshot::Sender<Result<(), String>>;

struct Outgoing {
    request_id: String,
    decision: Decision,
    reply: Reply,
}

pub struct IpcDaemonClient {
    mirror: Arc<Mutex<Option<Snapshot>>>,
    tx: broadcast::Sender<Message>,
    out: mpsc::UnboundedSender<Outgoing>,
    connected: watch::Receiver<bool>,
}

impl IpcDaemonClient {
    /// Starts the connection task for the daemon listening on `socket`.
    pub fn spawn(socket: PathBuf) -> Arc<Self> {
        let (tx, _) = broadcast::channel(256);
        let (out, out_rx) = mpsc::unbounded_channel();
        let (conn_tx, connected) = watch::channel(false);
        let mirror = Arc::new(Mutex::new(None));
        tauri::async_runtime::spawn(run(socket, mirror.clone(), tx.clone(), out_rx, conn_tx));
        Arc::new(Self {
            mirror,
            tx,
            out,
            connected,
        })
    }
}

impl DaemonClient for IpcDaemonClient {
    fn snapshot(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        let snap = self.mirror.lock().expect("mirror poisoned").clone();
        Box::pin(async move { snap.ok_or_else(|| OFFLINE.to_string()) })
    }

    fn respond(&self, request_id: String, decision: Decision) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            if !*self.connected.borrow() {
                return Err(OFFLINE.into());
            }
            let (reply, done) = oneshot::channel();
            self.out
                .send(Outgoing {
                    request_id,
                    decision,
                    reply,
                })
                .map_err(|_| OFFLINE.to_string())?;
            // A dropped sender means the connection closed before the daemon answered.
            done.await.unwrap_or_else(|_| Err(OFFLINE.into()))
        })
    }

    fn subscribe(&self) -> broadcast::Receiver<Message> {
        self.tx.subscribe()
    }

    fn connection(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }
}

async fn run(
    socket: PathBuf,
    mirror: Arc<Mutex<Option<Snapshot>>>,
    tx: broadcast::Sender<Message>,
    mut out_rx: mpsc::UnboundedReceiver<Outgoing>,
    conn_tx: watch::Sender<bool>,
) {
    let mut retry = FIRST_RETRY;
    loop {
        // Errors only mean "disconnected"; the next attempt decides what happens.
        let _ = session(&socket, &mirror, &tx, &mut out_rx, &conn_tx, &mut retry).await;
        *mirror.lock().expect("mirror poisoned") = None;
        conn_tx.send_replace(false);
        // Answers queued while the connection was going down cannot be delivered.
        while let Ok(o) = out_rx.try_recv() {
            let _ = o.reply.send(Err(OFFLINE.into()));
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(MAX_RETRY);
    }
}

async fn session(
    socket: &std::path::Path,
    mirror: &Mutex<Option<Snapshot>>,
    tx: &broadcast::Sender<Message>,
    out_rx: &mut mpsc::UnboundedReceiver<Outgoing>,
    conn_tx: &watch::Sender<bool>,
    retry: &mut Duration,
) -> io::Result<()> {
    let (mut reader, mut writer) = Connection::connect(socket).await?.into_split();
    writer
        .send(&Message::Hello {
            protocol: PROTOCOL.into(),
            role: Role::Ui,
            client: ClientInfo {
                name: "picket-app".into(),
                version: env!("CARGO_PKG_VERSION").into(),
            },
        })
        .await?;
    match reader.recv().await? {
        Some(Message::Welcome { protocol, .. }) if is_compatible(&protocol) => {}
        Some(Message::Error { message, .. }) => return Err(io::Error::other(message)),
        _ => return Err(io::Error::other("unexpected reply to hello")),
    }
    writer.send(&Message::Subscribe).await?;
    *retry = FIRST_RETRY;

    let mut waiting: HashMap<String, Reply> = HashMap::new();
    loop {
        tokio::select! {
            msg = reader.recv() => {
                let Some(msg) = msg? else { return Ok(()) };
                match &msg {
                    Message::Ack { request_id } => {
                        if let Some(r) = waiting.remove(request_id) {
                            let _ = r.send(Ok(()));
                        }
                        continue;
                    }
                    Message::Error { code, message, request_id: Some(id) } => {
                        if let Some(r) = waiting.remove(id) {
                            let _ = r.send(Err(user_message(*code, message)));
                        }
                        continue;
                    }
                    _ => {}
                }
                let first = apply(&mut mirror.lock().expect("mirror poisoned"), &msg);
                let _ = tx.send(msg);
                // Report "connected" only once the UI can be served a snapshot.
                if first {
                    conn_tx.send_replace(true);
                }
            }
            Some(o) = out_rx.recv() => {
                writer
                    .send(&Message::Response { request_id: o.request_id.clone(), decision: o.decision })
                    .await?;
                waiting.insert(o.request_id, o.reply);
            }
        }
    }
}

/// Updates the mirror; returns true when this message created it (the first snapshot).
fn apply(mirror: &mut Option<Snapshot>, msg: &Message) -> bool {
    if let Message::Snapshot { sessions, pending } = msg {
        let first = mirror.is_none();
        *mirror = Some(Snapshot {
            sessions: sessions.clone(),
            pending: pending.clone(),
        });
        return first;
    }
    let Some(m) = mirror.as_mut() else {
        return false;
    };
    match msg {
        Message::SessionUpdated { session } => {
            let same = |s: &&mut picket_protocol::SessionView| {
                s.session.agent == session.session.agent && s.session.id == session.session.id
            };
            if session.state == SessionState::Ended {
                m.sessions.retain(|s| {
                    !(s.session.agent == session.session.agent
                        && s.session.id == session.session.id)
                });
            } else if let Some(s) = m.sessions.iter_mut().find(same) {
                *s = session.clone();
            } else {
                m.sessions.push(session.clone());
            }
        }
        Message::RequestAdded { request } => m.pending.push(request.clone()),
        Message::RequestResolved { request_id, .. } => m.pending.retain(|r| &r.id != request_id),
        _ => {}
    }
    false
}

fn user_message(code: ErrorCode, message: &str) -> String {
    match code {
        ErrorCode::AlreadyResolved => "That request was already answered.".into(),
        ErrorCode::UnknownRequest => "That request is no longer waiting.".into(),
        _ => message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use picket_ipc::Listener;
    use picket_protocol::{
        DaemonInfo, Permission, Request, RequestKind, Resolution, Session, SessionView,
    };
    use serde_json::json;

    fn socket(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pk-app-{}-{name}.sock", std::process::id()))
    }

    fn request(id: &str) -> Request {
        Request {
            id: id.into(),
            ts: "2026-11-19T10:00:00.000Z".into(),
            session: Session {
                agent: "claude".into(),
                id: "s1".into(),
                cwd: "/tmp/p".into(),
                project: Some("p".into()),
                branch: None,
                terminal: None,
            },
            kind: RequestKind::Permission,
            timeout_ms: 600_000,
            permission: Some(Permission {
                tool: "Bash".into(),
                input: json!({"command": "ls"}),
                summary: "Run: ls".into(),
            }),
            question: None,
            plan: None,
            data: None,
        }
    }

    /// Accepts one client, checks the ui handshake, and returns its connection.
    async fn accept_ui(listener: &Listener) -> Connection {
        let mut c = listener.accept().await.unwrap();
        let Some(Message::Hello { role, .. }) = c.recv().await.unwrap() else {
            panic!("expected hello")
        };
        assert_eq!(role, Role::Ui);
        c.send(&Message::Welcome {
            protocol: PROTOCOL.into(),
            daemon: DaemonInfo {
                version: "test".into(),
            },
        })
        .await
        .unwrap();
        assert_eq!(c.recv().await.unwrap(), Some(Message::Subscribe));
        c
    }

    async fn wait_connected(client: &IpcDaemonClient, want: bool) {
        let mut rx = client.connection();
        tokio::time::timeout(Duration::from_secs(5), rx.wait_for(|c| *c == want))
            .await
            .expect("connection state did not change in time")
            .unwrap();
    }

    #[tokio::test]
    async fn mirrors_state_answers_and_reconnects() {
        let path = socket("main");
        let listener = Listener::bind(&path).unwrap();
        let client = IpcDaemonClient::spawn(path.clone());
        let mut events = client.subscribe();

        let mut daemon = accept_ui(&listener).await;
        daemon
            .send(&Message::Snapshot {
                sessions: vec![],
                pending: vec![],
            })
            .await
            .unwrap();
        wait_connected(&client, true).await;

        daemon
            .send(&Message::RequestAdded {
                request: request("r1"),
            })
            .await
            .unwrap();
        // Skip the snapshot, then expect the forwarded request.
        loop {
            if let Message::RequestAdded { request } = events.recv().await.unwrap() {
                assert_eq!(request.id, "r1");
                break;
            }
        }
        assert_eq!(client.snapshot().await.unwrap().pending.len(), 1);

        // respond → response on the wire → ack → Ok.
        let answer = tokio::spawn({
            let client = client.clone();
            async move {
                client
                    .respond(
                        "r1".into(),
                        Decision::Allow {
                            updated_input: None,
                        },
                    )
                    .await
            }
        });
        let Some(Message::Response { request_id, .. }) = daemon.recv().await.unwrap() else {
            panic!("expected response")
        };
        assert_eq!(request_id, "r1");
        daemon.send(&Message::Ack { request_id }).await.unwrap();
        assert_eq!(answer.await.unwrap(), Ok(()));

        // A second answer gets a plain-language error.
        let again = tokio::spawn({
            let client = client.clone();
            async move { client.respond("r1".into(), Decision::Defer).await }
        });
        let _ = daemon.recv().await.unwrap();
        daemon
            .send(&Message::Error {
                code: ErrorCode::AlreadyResolved,
                message: "first response wins".into(),
                request_id: Some("r1".into()),
            })
            .await
            .unwrap();
        assert_eq!(
            again.await.unwrap(),
            Err("That request was already answered.".into())
        );

        daemon
            .send(&Message::RequestResolved {
                request_id: "r1".into(),
                resolution: Resolution::Allowed,
                reason: None,
            })
            .await
            .unwrap();
        daemon
            .send(&Message::SessionUpdated {
                session: SessionView {
                    session: request("x").session,
                    state: SessionState::Working,
                    last_event_at: "2026-11-19T10:00:01.000Z".into(),
                    activity: None,
                },
            })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let snap = client.snapshot().await.unwrap();
        assert!(snap.pending.is_empty());
        assert_eq!(snap.sessions.len(), 1);

        // Daemon goes away → offline, snapshot and respond fail.
        drop(daemon);
        wait_connected(&client, false).await;
        assert!(client.snapshot().await.is_err());
        assert!(client.respond("r2".into(), Decision::Defer).await.is_err());

        // It comes back → the client reconnects and resyncs from the new snapshot.
        let mut daemon = accept_ui(&listener).await;
        daemon
            .send(&Message::Snapshot {
                sessions: vec![],
                pending: vec![request("r3")],
            })
            .await
            .unwrap();
        wait_connected(&client, true).await;
        assert_eq!(client.snapshot().await.unwrap().pending[0].id, "r3");
        drop(listener);
    }
}
