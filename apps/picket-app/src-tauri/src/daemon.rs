//! The tray app's view of the Picket daemon.
//!
//! [`DaemonClient`] is what the Tauri commands and the event forwarder talk to. Phase 1
//! ships [`MockDaemonClient`] with scripted demo data (the same data as
//! `src/lib/demo.ts`). The real client arrives in Phase 2.
//
// TODO(lead): real picket-ipc client. Implement `DaemonClient` for a `PicketIpcClient` that:
//   1. connects with `picket_ipc::Connection::connect(&picket_ipc::default_socket_path())`,
//      sends `hello { protocol: PROTOCOL, role: ui, client: {name: "picket-app", version} }`,
//      waits for `welcome`, then sends `subscribe`;
//   2. keeps a local mirror of `{sessions, pending}` from the first `snapshot` and every
//      later `session-updated` / `request-added` / `request-resolved`, so `snapshot()` is
//      served from the mirror;
//   3. re-broadcasts every daemon → UI message on the `subscribe()` channel;
//   4. `respond()` sends `response { requestId, decision }` and resolves on the matching
//      `ack` (Ok) or `error` (Err with the error message);
//   5. on disconnect, broadcasts nothing further, makes `snapshot()` fail (the UI shows
//      "Picket is offline") and reconnects with backoff, then broadcasts a fresh
//      `Message::Snapshot` so the UI and tray resync.
// Then swap `MockDaemonClient::with_demo()` for it in `lib.rs::run`.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use picket_protocol::{
    Decision, Event, EventData, EventKind, Message, Permission, Question, QuestionOption,
    QuestionSet, Request, RequestKind, Resolution, Session, SessionState, SessionView, Terminal,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::broadcast;

// The Phase 2 client (TODO(lead) above) is built on picket-ipc; keep the dependency linked.
use picket_ipc as _;

/// What the `snapshot` command returns: the payload of a protocol `snapshot` message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub sessions: Vec<SessionView>,
    pub pending: Vec<Request>,
}

impl Snapshot {
    /// The same data as a protocol message, for resyncing the UI over `picket://message`.
    pub fn into_message(self) -> Message {
        Message::Snapshot {
            sessions: self.sessions,
            pending: self.pending,
        }
    }
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The daemon as seen by the tray app. Object-safe so it can live in Tauri state as
/// `Arc<dyn DaemonClient>`.
pub trait DaemonClient: Send + Sync + 'static {
    /// Current sessions and pending requests. Errs when the daemon is unreachable.
    fn snapshot(&self) -> BoxFuture<'_, Result<Snapshot, String>>;
    /// Answer a pending request. Errs with a user-safe message on failure.
    fn respond(&self, request_id: String, decision: Decision) -> BoxFuture<'_, Result<(), String>>;
    /// Every daemon → UI message from now on (`session-updated`, `request-added`, …).
    fn subscribe(&self) -> broadcast::Receiver<Message>;
}

/// In-memory stand-in for the daemon, with scripted demo data.
pub struct MockDaemonClient {
    state: Mutex<Snapshot>,
    tx: broadcast::Sender<Message>,
}

impl MockDaemonClient {
    pub fn new(snapshot: Snapshot) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            state: Mutex::new(snapshot),
            tx,
        }
    }

    /// The demo: 3 sessions across 2 agents (see `demo_snapshot`).
    pub fn with_demo() -> Self {
        Self::new(demo_snapshot(now_millis()))
    }

    fn emit(&self, msg: Message) {
        // No receivers is fine: nobody is listening yet.
        let _ = self.tx.send(msg);
    }

    fn set_session_state(&self, agent: &str, id: &str, state: SessionState) {
        let updated = {
            let mut snap = self.state.lock().expect("mock state poisoned");
            snap.sessions
                .iter_mut()
                .find(|s| s.session.agent == agent && s.session.id == id)
                .map(|s| {
                    s.state = state;
                    s.last_event_at = rfc3339(now_millis());
                    s.clone()
                })
        };
        if let Some(session) = updated {
            self.emit(Message::SessionUpdated { session });
        }
    }

    /// Scripted story for the demo: infra (Codex) finishes its turn after a while.
    pub async fn play_demo(self: Arc<Self>, after: Duration) {
        tokio::time::sleep(after).await;
        let session = {
            let snap = self.state.lock().expect("mock state poisoned");
            snap.sessions
                .iter()
                .find(|s| s.session.project.as_deref() == Some("infra"))
                .map(|s| s.session.clone())
        };
        let Some(session) = session else { return };
        self.set_session_state(&session.agent, &session.id, SessionState::Done);
        self.emit(Message::EventAdded {
            event: Event {
                id: "evt-infra-done".into(),
                ts: rfc3339(now_millis()),
                session,
                kind: EventKind::TurnDone,
                title: None,
                detail: None,
                data: Some(EventData {
                    message: Some("Terraform plan is clean. No changes.".into()),
                    ..Default::default()
                }),
            },
        });
    }
}

impl DaemonClient for MockDaemonClient {
    fn snapshot(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        let snap = self.state.lock().expect("mock state poisoned").clone();
        Box::pin(async move { Ok(snap) })
    }

    fn respond(&self, request_id: String, decision: Decision) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let req = {
                let mut snap = self.state.lock().expect("mock state poisoned");
                let idx = snap
                    .pending
                    .iter()
                    .position(|r| r.id == request_id)
                    .ok_or_else(|| format!("unknown request {request_id}"))?;
                snap.pending.remove(idx)
            };
            let (resolution, after) = match decision {
                Decision::Allow { .. } => (Resolution::Allowed, SessionState::Working),
                Decision::Answer { .. } => (Resolution::Answered, SessionState::Working),
                Decision::Deny { .. } => (Resolution::Denied, SessionState::Idle),
                Decision::Defer => (Resolution::Deferred, SessionState::Idle),
            };
            self.emit(Message::RequestResolved {
                request_id,
                resolution,
                reason: None,
            });
            self.set_session_state(&req.session.agent, &req.session.id, after);
            Ok(())
        })
    }

    fn subscribe(&self) -> broadcast::Receiver<Message> {
        self.tx.subscribe()
    }
}

/// Demo data, mirrored by `src/lib/demo.ts`.
pub fn demo_snapshot(now_ms: u64) -> Snapshot {
    let ago = |ms: u64| rfc3339(now_ms.saturating_sub(ms));
    let session =
        |agent: &str, id: &str, project: &str, branch: &str, app: &str, tty: &str, pid| Session {
            agent: agent.into(),
            id: id.into(),
            cwd: format!("/Users/dev/code/{project}"),
            project: Some(project.into()),
            branch: Some(branch.into()),
            terminal: Some(Terminal {
                app: Some(app.into()),
                tty: Some(tty.into()),
                pid: Some(pid),
            }),
        };
    let api = session(
        "claude",
        "8f1c2a7e-api",
        "api-service",
        "main",
        "iTerm.app",
        "/dev/ttys004",
        4242,
    );
    let web = session(
        "claude",
        "3b9d0c41-web",
        "web-app",
        "feat/session-store",
        "vscode",
        "/dev/ttys007",
        5150,
    );
    let infra = session(
        "codex",
        "c0dex-infra-01",
        "infra",
        "main",
        "Apple_Terminal",
        "/dev/ttys002",
        6001,
    );

    let view = |session: &Session, state, ms| SessionView {
        session: session.clone(),
        state,
        last_event_at: ago(ms),
    };
    let sessions = vec![
        view(&api, SessionState::NeedsPermission, 12_000),
        view(&web, SessionState::Asking, 40_000),
        view(&infra, SessionState::Working, 5_000),
    ];

    let option = |label: &str, description: &str| QuestionOption {
        label: label.into(),
        description: Some(description.into()),
    };
    let command = "npm test -- --runInBand --coverage=false";
    let pending = vec![
        Request {
            id: "req-question-web".into(),
            ts: ago(40_000),
            session: web,
            kind: RequestKind::Question,
            timeout_ms: RequestKind::Question.default_timeout_ms(),
            permission: None,
            question: Some(QuestionSet {
                questions: vec![Question {
                    question: "Which database should I use for the session store?".into(),
                    header: Some("Database".into()),
                    multi_select: false,
                    options: vec![
                        option("Postgres", "Already in docker-compose.yml"),
                        option("SQLite", "A single file in ./data"),
                        option("Redis", "Fast, but needs a new service"),
                    ],
                }],
            }),
            plan: None,
            data: None,
        },
        Request {
            id: "req-permission-api".into(),
            ts: ago(12_000),
            session: api,
            kind: RequestKind::Permission,
            timeout_ms: RequestKind::Permission.default_timeout_ms(),
            permission: Some(Permission {
                tool: "Bash".into(),
                summary: format!("Run: {command}"),
                input: json!({ "command": command, "description": "Run the test suite serially" }),
            }),
            question: None,
            plan: None,
            data: None,
        },
    ];
    Snapshot { sessions, pending }
}

pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// RFC 3339 UTC timestamp with milliseconds, e.g. `2026-11-19T10:15:30.123Z`.
pub fn rfc3339(epoch_ms: u64) -> String {
    let secs = epoch_ms / 1000;
    let ms = epoch_ms % 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant), proleptic Gregorian.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(1_795_080_930_123), "2026-11-19T09:35:30.123Z");
        assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn demo_has_three_sessions_across_two_agents() {
        let snap = demo_snapshot(1_795_080_930_000);
        assert_eq!(snap.sessions.len(), 3);
        let mut agents: Vec<_> = snap
            .sessions
            .iter()
            .map(|s| s.session.agent.as_str())
            .collect();
        agents.dedup();
        assert_eq!(agents, ["claude", "codex"]);
        assert_eq!(snap.pending.len(), 2);
    }

    #[test]
    fn snapshot_serializes_like_the_protocol() {
        let snap = demo_snapshot(0);
        let v = serde_json::to_value(&snap).unwrap();
        assert_eq!(v["pending"][1]["timeoutMs"], 600_000);
        assert_eq!(v["sessions"][0]["state"], "needs-permission");
        assert_eq!(v["sessions"][0]["lastEventAt"], "1970-01-01T00:00:00.000Z");
        let msg = serde_json::to_value(snap.into_message()).unwrap();
        assert_eq!(msg["type"], "snapshot");
    }

    #[tokio::test]
    async fn respond_resolves_and_updates_the_session() {
        let client = MockDaemonClient::with_demo();
        let mut rx = client.subscribe();
        client
            .respond(
                "req-permission-api".into(),
                Decision::Deny { message: None },
            )
            .await
            .unwrap();
        match rx.recv().await.unwrap() {
            Message::RequestResolved {
                request_id,
                resolution,
                ..
            } => {
                assert_eq!(request_id, "req-permission-api");
                assert_eq!(resolution, Resolution::Denied);
            }
            other => panic!("unexpected {other:?}"),
        }
        match rx.recv().await.unwrap() {
            Message::SessionUpdated { session } => assert_eq!(session.state, SessionState::Idle),
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(client.snapshot().await.unwrap().pending.len(), 1);
        assert!(
            client
                .respond("req-permission-api".into(), Decision::Defer)
                .await
                .is_err()
        );
    }

    #[test]
    fn decision_json_from_the_ui_deserializes() {
        let d: Decision =
            serde_json::from_str(r#"{"kind":"answer","answers":{"Which?":"red, blue"}}"#).unwrap();
        assert!(matches!(d, Decision::Answer { answers } if answers["Which?"] == "red, blue"));
        let d: Decision = serde_json::from_str(r#"{"kind":"deny","message":"no"}"#).unwrap();
        assert_eq!(
            d,
            Decision::Deny {
                message: Some("no".into())
            }
        );
    }
}
