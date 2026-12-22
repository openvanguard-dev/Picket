//! `picket daemon`: owns sessions and pending requests, routes decisions from
//! UIs to waiting hooks, and applies the rules in `spec/protocol.md` §5.
//!
//! All state lives behind one mutex that is never held across an `.await`.
//! Each connection has a writer task fed by an unbounded channel, so sending
//! to any client is a non-blocking `tx.send`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use picket_ipc::{Connection, Listener};
use picket_protocol::{
    Activity, CancelReason, DaemonInfo, Decision, ErrorCode, Event, EventKind, Message, PROTOCOL,
    Request, RequestKind, Resolution, Role, Session, SessionState, SessionView, TokenUsage,
    is_compatible,
};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::agent::{self, UsageTally};

/// How often the resolution watcher re-reads a Claude transcript.
const WATCH_INTERVAL: Duration = Duration::from_millis(500);
/// How many recently resolved request ids we remember for `already-resolved`.
const RESOLVED_MEMORY: usize = 4096;
/// Unfinished `tool-started` events remembered per session for pairing.
const TOOL_STARTS_PER_SESSION: usize = 64;
/// Least time between two transcript reads of one session's usage.
const USAGE_DEBOUNCE: Duration = Duration::from_millis(750);
/// After a turn or subagent ends, read usage once more after this delay to catch
/// lines written after the hook fired.
const USAGE_SETTLE: Duration = Duration::from_secs(2);
/// Finished subagent ids remembered per session, so late tool events don't revive them.
const FINISHED_AGENTS_PER_SESSION: usize = 1024;

type Tx = mpsc::UnboundedSender<Message>;
type SessionKey = (String, String);

/// Runs the daemon in the foreground until SIGINT/SIGTERM.
/// How long blocking requests (questions, plans) wait for a UI before going back to the
/// terminal. The agent's terminal is held while they wait (spec/protocol.md §5 rule 2).
pub const DEFAULT_QUESTION_WAIT: Duration = Duration::from_secs(30);

pub async fn run(socket: &Path, question_wait: Duration) -> anyhow::Result<()> {
    let listener = Listener::bind(socket)
        .map_err(|e| anyhow::anyhow!("cannot listen on {}: {e}", socket.display()))?;
    tracing::info!(socket = %socket.display(), "picket daemon listening");
    let daemon = Daemon::with_question_wait(question_wait);
    let next_conn = AtomicU64::new(1);

    #[cfg(unix)]
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    #[cfg(unix)]
    let terminate = async move {
        sigterm.recv().await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::pin!(terminate);

    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(conn) => {
                    let id = next_conn.fetch_add(1, Ordering::Relaxed);
                    tokio::spawn(serve(daemon.clone(), id, conn));
                }
                Err(e) => tracing::warn!(error = %e, "accept failed"),
            },
            _ = tokio::signal::ctrl_c() => break,
            _ = &mut terminate => break,
        }
    }

    tracing::info!("shutting down");
    drop(listener); // stop accepting and remove the socket file
    daemon.shutdown();
    // Let writer tasks flush the `cancel` messages before the process exits.
    tokio::time::sleep(Duration::from_millis(150)).await;
    Ok(())
}

/// Serves one client connection: handshake, then message loop.
async fn serve(daemon: Arc<Daemon>, conn_id: u64, conn: Connection) {
    let (mut reader, mut writer) = conn.into_split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
    let writer_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match writer.send(&msg).await {
                Ok(()) => {}
                // Over 1 MiB: nothing was written, the stream is intact; drop just this message.
                Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                    tracing::warn!(conn = conn_id, error = %e, "dropped oversized message");
                }
                Err(e) => {
                    tracing::debug!(conn = conn_id, error = %e, "write failed");
                    break;
                }
            }
        }
    });

    let role = match reader.recv().await {
        Ok(Some(Message::Hello {
            protocol,
            role,
            client,
        })) => {
            if !is_compatible(&protocol) {
                let _ = tx.send(error(
                    ErrorCode::VersionMismatch,
                    format!("daemon speaks {PROTOCOL}, client sent {protocol}"),
                    None,
                ));
                drop(tx);
                let _ = writer_task.await;
                return;
            }
            tracing::debug!(conn = conn_id, ?role, client = %client.name, "hello");
            let _ = tx.send(Message::Welcome {
                protocol: PROTOCOL.into(),
                daemon: DaemonInfo {
                    version: env!("CARGO_PKG_VERSION").into(),
                },
            });
            role
        }
        Ok(Some(_)) | Err(_) => {
            let _ = tx.send(error(
                ErrorCode::BadMessage,
                "the first message must be hello".into(),
                None,
            ));
            drop(tx);
            let _ = writer_task.await;
            return;
        }
        Ok(None) => return,
    };

    loop {
        match reader.recv().await {
            Ok(Some(msg)) => daemon.handle(conn_id, &role, &tx, msg),
            Ok(None) => break,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                let _ = tx.send(error(ErrorCode::BadMessage, e.to_string(), None));
            }
            Err(e) => {
                tracing::debug!(conn = conn_id, error = %e, "read failed");
                break;
            }
        }
    }
    daemon.disconnected(conn_id);
}

fn error(code: ErrorCode, message: String, request_id: Option<String>) -> Message {
    Message::Error {
        code,
        message,
        request_id,
    }
}

/// How a pending request ends.
#[derive(Debug, Clone)]
enum Outcome {
    /// A UI/ctl answered; the hook gets `decision`.
    Decided(Decision),
    /// The hook gets `cancel` with this reason.
    Cancelled(CancelReason),
    /// The hook is gone; nothing to send.
    HookGone,
}

struct SessionEntry {
    session: Session,
    /// State from the last activity event; pending requests override it.
    base: SessionState,
    last_event_at: String,
    /// Running subagents: id → type. Read-only insight.
    subagents: BTreeMap<String, Option<String>>,
    /// Subagents that finished; their late tool events must not count them again.
    finished_agents: HashSet<String>,
    /// Token usage read from the transcripts, when the agent exposes it.
    usage: Option<TokenUsage>,
}

/// What a session's usage worker should do next.
#[derive(Debug)]
enum UsageKick {
    /// Read new transcript lines.
    Refresh,
    /// Read now, and once more after [`USAGE_SETTLE`].
    Settle,
    /// Also read this transcript (a subagent's), then read.
    Track(PathBuf),
}

/// A per-session task that tallies token usage from the agent's transcripts.
struct UsageWorker {
    kick: mpsc::UnboundedSender<UsageKick>,
    task: AbortHandle,
}

struct Pending {
    request: Request,
    seq: u64,
    hook: Tx,
    hook_conn: u64,
    /// The agent's tool call id, once known (exact-match resolution, rule 5a).
    tool_use_id: Option<String>,
    watcher: Option<AbortHandle>,
    timer: Option<AbortHandle>,
}

struct ToolStart {
    tool: String,
    input: Value,
    tool_use_id: String,
}

struct Subscriber {
    role: Role,
    tx: Tx,
}

#[derive(Default)]
struct State {
    next_seq: u64,
    sessions: HashMap<SessionKey, SessionEntry>,
    pending: HashMap<String, Pending>,
    resolved: VecDeque<String>,
    subscribers: HashMap<u64, Subscriber>,
    tool_starts: HashMap<SessionKey, VecDeque<ToolStart>>,
    usage_workers: HashMap<SessionKey, UsageWorker>,
    shutting_down: bool,
}

/// Shared daemon state.
pub(crate) struct Daemon {
    state: Mutex<State>,
    /// Upper bound on how long a blocking request may hold the agent's terminal.
    question_wait: Duration,
}

impl Daemon {
    #[cfg(test)]
    fn new() -> Arc<Daemon> {
        Self::with_question_wait(DEFAULT_QUESTION_WAIT)
    }

    fn with_question_wait(question_wait: Duration) -> Arc<Daemon> {
        Arc::new(Daemon {
            state: Mutex::new(State::default()),
            question_wait,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn handle(self: &Arc<Self>, conn: u64, role: &Role, tx: &Tx, msg: Message) {
        let reply = |m: Message| {
            let _ = tx.send(m);
        };
        let bad = |what: &str| error(ErrorCode::BadMessage, what.into(), None);
        match (role, msg) {
            (Role::Hook, Message::Event(ev)) => self.on_event(ev),
            (Role::Hook, Message::Request(req)) => self.on_request(conn, tx, req),
            (Role::Ui | Role::Ctl, Message::Subscribe) => {
                let mut st = self.lock();
                reply(st.snapshot());
                st.subscribers.insert(
                    conn,
                    Subscriber {
                        role: role.clone(),
                        tx: tx.clone(),
                    },
                );
            }
            (Role::Ui | Role::Ctl, Message::List) => reply(self.lock().snapshot()),
            (
                Role::Ui | Role::Ctl,
                Message::Response {
                    request_id,
                    decision,
                },
            ) => reply(self.on_response(request_id, decision)),
            (_, Message::Hello { .. }) => reply(bad("duplicate hello")),
            (_, m) => reply(bad(&format!(
                "message type {} is not accepted from role {role:?}",
                type_name(&m)
            ))),
        }
    }

    fn on_event(self: &Arc<Self>, ev: Event) {
        let mut st = self.lock();
        let key = st.upsert_session(&ev.session, &ev.ts);
        let data = ev.data.clone().unwrap_or_default();
        tracing::debug!(session = %key.1, kind = ?ev.kind, "event");
        self.track_subagents(&mut st, &key, ev.kind, &data);
        self.kick_usage(&mut st, &key, ev.kind, &data);
        let base = match ev.kind {
            EventKind::SessionStart => Some(SessionState::Idle),
            // Subagents show in the session's activity, not its state.
            EventKind::SubagentStarted | EventKind::SubagentFinished => None,
            EventKind::ToolStarted => {
                if let (Some(tool), Some(id)) = (data.tool.clone(), data.tool_use_id.clone()) {
                    let input = data.tool_input.clone().unwrap_or(Value::Null);
                    self.pair_tool_start(&mut st, &key, &tool, &input, &id);
                    let starts = st.tool_starts.entry(key.clone()).or_default();
                    starts.push_back(ToolStart {
                        tool,
                        input,
                        tool_use_id: id,
                    });
                    if starts.len() > TOOL_STARTS_PER_SESSION {
                        starts.pop_front();
                    }
                }
                Some(SessionState::Working)
            }
            EventKind::ToolFinished => {
                if let Some(id) = &data.tool_use_id {
                    if let Some(starts) = st.tool_starts.get_mut(&key) {
                        starts.retain(|s| &s.tool_use_id != id);
                    }
                    let hits: Vec<String> = st
                        .pending
                        .iter()
                        .filter(|(_, p)| p.tool_use_id.as_deref() == Some(id))
                        .map(|(rid, _)| rid.clone())
                        .collect();
                    for rid in hits {
                        st.resolve(&rid, Outcome::Cancelled(CancelReason::ResolvedElsewhere));
                    }
                }
                Some(SessionState::Working)
            }
            EventKind::PromptSubmitted | EventKind::TurnDone | EventKind::SessionEnd => {
                let reason = if ev.kind == EventKind::SessionEnd {
                    CancelReason::SessionEnded
                } else {
                    CancelReason::ResolvedElsewhere
                };
                for rid in st.pending_of(&key) {
                    st.resolve(&rid, Outcome::Cancelled(reason));
                }
                st.tool_starts.remove(&key);
                Some(match ev.kind {
                    EventKind::PromptSubmitted => SessionState::Working,
                    EventKind::TurnDone => SessionState::Done,
                    _ => SessionState::Ended,
                })
            }
            EventKind::Notification => None,
        };
        if let Some(entry) = st.sessions.get_mut(&key)
            && let Some(b) = base
        {
            entry.base = b;
        }
        // Subagent events only change the session's activity. They are not sent as
        // `event-added`, so clients built before these kinds existed keep decoding.
        if !matches!(
            ev.kind,
            EventKind::SubagentStarted | EventKind::SubagentFinished
        ) {
            st.broadcast(&Message::EventAdded { event: ev.clone() });
        }
        st.broadcast_session(&key);
        if ev.kind == EventKind::SessionEnd {
            st.sessions.remove(&key);
            if let Some(w) = st.usage_workers.remove(&key) {
                w.task.abort();
            }
        }
    }

    /// Keeps the set of running subagents of a session (read-only insight).
    fn track_subagents(
        &self,
        st: &mut State,
        key: &SessionKey,
        kind: EventKind,
        data: &picket_protocol::EventData,
    ) {
        let Some(entry) = st.sessions.get_mut(key) else {
            return;
        };
        match (kind, &data.agent_id) {
            (EventKind::SubagentFinished, Some(id)) => {
                entry.subagents.remove(id);
                if entry.finished_agents.len() >= FINISHED_AGENTS_PER_SESSION {
                    entry.finished_agents.clear();
                }
                entry.finished_agents.insert(id.clone());
            }
            // A start, or a tool call inside a subagent the daemon has not seen start
            // (it started before the daemon did).
            (
                EventKind::SubagentStarted | EventKind::ToolStarted | EventKind::ToolFinished,
                Some(id),
            ) if !entry.finished_agents.contains(id) => {
                let ty = entry.subagents.entry(id.clone()).or_default();
                if data.agent_type.is_some() {
                    ty.clone_from(&data.agent_type);
                }
            }
            // The agent reports which background subagents still run when a turn ends.
            (EventKind::TurnDone, _) => {
                if let Some(running) = &data.running_agents {
                    entry.subagents.retain(|id, _| running.contains(id));
                    for id in running {
                        if !entry.finished_agents.contains(id) {
                            entry.subagents.entry(id.clone()).or_default();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Starts or nudges the session's usage worker. Only Claude transcripts are read:
    /// other agents' formats are not a stable interface, so they show no tokens.
    fn kick_usage(
        self: &Arc<Self>,
        st: &mut State,
        key: &SessionKey,
        kind: EventKind,
        data: &picket_protocol::EventData,
    ) {
        if key.0 != "claude" || kind == EventKind::SessionEnd {
            return;
        }
        let Some(main) = data.transcript_path.as_deref() else {
            return;
        };
        if !st.usage_workers.contains_key(key) {
            let worker = self.spawn_usage_worker(key.clone(), PathBuf::from(main));
            st.usage_workers.insert(key.clone(), worker);
        }
        let Some(w) = st.usage_workers.get(key) else {
            return;
        };
        if let Some(path) = &data.agent_transcript_path {
            let _ = w.kick.send(UsageKick::Track(PathBuf::from(path)));
        }
        let _ = w.kick.send(match kind {
            EventKind::TurnDone | EventKind::SubagentFinished => UsageKick::Settle,
            _ => UsageKick::Refresh,
        });
    }

    fn spawn_usage_worker(self: &Arc<Self>, key: SessionKey, main: PathBuf) -> UsageWorker {
        let (kick, mut rx) = mpsc::unbounded_channel::<UsageKick>();
        let me = self.clone();
        let task = tokio::spawn(async move {
            let mut tally = Some(UsageTally::new(main));
            let mut settle_at: Option<tokio::time::Instant> = None;
            loop {
                let next = match settle_at {
                    Some(at) => tokio::select! {
                        k = rx.recv() => k,
                        () = tokio::time::sleep_until(at) => {
                            settle_at = None;
                            Some(UsageKick::Refresh)
                        }
                    },
                    None => rx.recv().await,
                };
                let Some(first) = next else { return };
                // Take everything queued, so a burst of hook events costs one read.
                let mut kicks = vec![first];
                while let Ok(k) = rx.try_recv() {
                    kicks.push(k);
                }
                let Some(mut t) = tally.take() else { return };
                for k in kicks {
                    match k {
                        UsageKick::Track(p) => t.track(p),
                        UsageKick::Settle => {
                            settle_at = Some(tokio::time::Instant::now() + USAGE_SETTLE);
                        }
                        UsageKick::Refresh => {}
                    }
                }
                let Ok((t, result)) = tokio::task::spawn_blocking(move || {
                    let r = t.refresh();
                    (t, r)
                })
                .await
                else {
                    return;
                };
                match result {
                    Ok(true) => {
                        if let Some(total) = t.total() {
                            me.lock().set_usage(&key, total);
                        }
                    }
                    Ok(false) => {}
                    Err(e) => tracing::debug!(session = %key.1, error = %e, "usage read failed"),
                }
                tally = Some(t);
                tokio::time::sleep(USAGE_DEBOUNCE).await;
            }
        });
        UsageWorker {
            kick,
            task: task.abort_handle(),
        }
    }

    /// Pairs a new `tool-started` with the oldest pending permission of the same
    /// session, tool and input that has no tool call id yet.
    fn pair_tool_start(
        self: &Arc<Self>,
        st: &mut State,
        key: &SessionKey,
        tool: &str,
        input: &Value,
        tool_use_id: &str,
    ) {
        if st
            .pending
            .values()
            .any(|p| p.tool_use_id.as_deref() == Some(tool_use_id))
        {
            return;
        }
        let candidate = st
            .pending
            .iter()
            .filter(|(_, p)| {
                p.tool_use_id.is_none()
                    && session_key(&p.request.session) == *key
                    && p.request
                        .permission
                        .as_ref()
                        .is_some_and(|perm| perm.tool == tool && perm.input == *input)
            })
            .min_by_key(|(_, p)| p.seq)
            .map(|(id, _)| id.clone());
        if let Some(rid) = candidate {
            if let Some(p) = st.pending.get_mut(&rid) {
                p.tool_use_id = Some(tool_use_id.to_owned());
            }
            self.start_watcher(st, &rid);
        }
    }

    fn on_request(self: &Arc<Self>, conn: u64, tx: &Tx, req: Request) {
        let mut st = self.lock();
        if st.shutting_down {
            let _ = tx.send(Message::Cancel {
                request_id: req.id,
                reason: CancelReason::DaemonShutdown,
            });
            return;
        }
        if st.pending.contains_key(&req.id) || st.resolved.contains(&req.id) {
            let _ = tx.send(error(
                ErrorCode::BadMessage,
                "duplicate request id".into(),
                Some(req.id),
            ));
            return;
        }
        let key = st.upsert_session(&req.session, &req.ts);
        let mut req = req;
        if let Some(entry) = st.sessions.get(&key) {
            req.session = entry.session.clone();
        }
        tracing::info!(id = %req.id, kind = ?req.kind, session = %key.1, "request");

        // Blocking kinds hold the terminal: cap their wait, so the UI's countdown is right too.
        if req.kind.blocks_terminal() {
            let cap = u64::try_from(self.question_wait.as_millis()).unwrap_or(u64::MAX);
            req.timeout_ms = req.timeout_ms.min(cap);
        }

        // Rule 2: blocking kinds defer at once when nobody is watching (or the wait is 0).
        if req.kind.blocks_terminal() && (!st.has_ui() || req.timeout_ms == 0) {
            tracing::info!(id = %req.id, "no UI connected, deferring");
            let _ = tx.send(Message::Decision {
                request_id: req.id.clone(),
                decision: Decision::Defer,
            });
            st.broadcast(&Message::RequestAdded {
                request: req.clone(),
            });
            st.broadcast(&Message::RequestResolved {
                request_id: req.id.clone(),
                resolution: Resolution::Deferred,
                reason: None,
            });
            st.remember_resolved(req.id);
            st.broadcast_session(&key);
            return;
        }

        // Rule 5a: learn the tool call id, from the request or the latest
        // matching unpaired tool-started of this session.
        let mut tool_use_id = req.data.as_ref().and_then(|d| d.tool_use_id.clone());
        if tool_use_id.is_none()
            && let Some(perm) = &req.permission
        {
            let taken: Vec<&str> = st
                .pending
                .values()
                .filter_map(|p| p.tool_use_id.as_deref())
                .collect();
            tool_use_id = st.tool_starts.get(&key).and_then(|starts| {
                starts
                    .iter()
                    .rev()
                    .find(|s| {
                        s.tool == perm.tool
                            && s.input == perm.input
                            && !taken.contains(&s.tool_use_id.as_str())
                    })
                    .map(|s| s.tool_use_id.clone())
            });
        }

        let id = req.id.clone();
        let timeout = Duration::from_millis(req.timeout_ms);
        st.next_seq += 1;
        let seq = st.next_seq;
        st.pending.insert(
            id.clone(),
            Pending {
                request: req.clone(),
                seq,
                hook: tx.clone(),
                hook_conn: conn,
                tool_use_id,
                watcher: None,
                timer: None,
            },
        );
        let me = self.clone();
        let timer_id = id.clone();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(timeout).await;
            tracing::info!(id = %timer_id, "request timed out");
            me.lock()
                .resolve(&timer_id, Outcome::Cancelled(CancelReason::Timeout));
        });
        if let Some(p) = st.pending.get_mut(&id) {
            p.timer = Some(timer.abort_handle());
        }
        self.start_watcher(&mut st, &id);
        st.broadcast(&Message::RequestAdded { request: req });
        st.broadcast_session(&key);
    }

    /// Rule 6: tails the Claude transcript of a permission with a known tool call id.
    fn start_watcher(self: &Arc<Self>, st: &mut State, id: &str) {
        let Some(p) = st.pending.get_mut(id) else {
            return;
        };
        if p.watcher.is_some()
            || p.request.kind != RequestKind::Permission
            || p.request.session.agent != "claude"
        {
            return;
        }
        let Some(tool_use_id) = p.tool_use_id.clone() else {
            return;
        };
        let Some(path) = p
            .request
            .data
            .as_ref()
            .and_then(|d| d.transcript_path.clone())
            .map(PathBuf::from)
        else {
            return;
        };
        let me = self.clone();
        let rid = id.to_owned();
        let task = tokio::spawn(async move {
            loop {
                let (p, t) = (path.clone(), tool_use_id.clone());
                let hit =
                    tokio::task::spawn_blocking(move || agent::transcript_has_result(&p, &t)).await;
                if let Ok(Ok(true)) = hit {
                    tracing::info!(id = %rid, "answered in the terminal (transcript)");
                    me.lock()
                        .resolve(&rid, Outcome::Cancelled(CancelReason::ResolvedElsewhere));
                    return;
                }
                tokio::time::sleep(WATCH_INTERVAL).await;
            }
        });
        p.watcher = Some(task.abort_handle());
    }

    fn on_response(self: &Arc<Self>, request_id: String, decision: Decision) -> Message {
        let mut st = self.lock();
        let Some(p) = st.pending.get(&request_id) else {
            let (code, message) = if st.resolved.contains(&request_id) {
                (ErrorCode::AlreadyResolved, "request is already resolved")
            } else {
                (ErrorCode::UnknownRequest, "no such request")
            };
            return error(code, message.into(), Some(request_id));
        };
        let fits = match (&decision, p.request.kind) {
            (Decision::Answer { .. }, kind) => kind == RequestKind::Question,
            (Decision::Allow { .. }, kind) => kind != RequestKind::Question,
            (Decision::Deny { .. } | Decision::Defer, _) => true,
        };
        if !fits {
            return error(
                ErrorCode::BadMessage,
                format!(
                    "decision {} does not fit a {:?} request",
                    decision_name(&decision),
                    p.request.kind
                ),
                Some(request_id),
            );
        }
        tracing::info!(id = %request_id, decision = decision_name(&decision), "response");
        st.resolve(&request_id, Outcome::Decided(decision));
        Message::Ack { request_id }
    }

    fn disconnected(&self, conn: u64) {
        let mut st = self.lock();
        st.subscribers.remove(&conn);
        let gone: Vec<String> = st
            .pending
            .iter()
            .filter(|(_, p)| p.hook_conn == conn)
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            tracing::info!(%id, "hook disconnected");
            st.resolve(&id, Outcome::HookGone);
        }
    }

    fn shutdown(&self) {
        let mut st = self.lock();
        st.shutting_down = true;
        let ids: Vec<String> = st.pending.keys().cloned().collect();
        for id in ids {
            st.resolve(&id, Outcome::Cancelled(CancelReason::DaemonShutdown));
        }
        st.subscribers.clear();
        for (_, w) in st.usage_workers.drain() {
            w.task.abort();
        }
    }
}

impl State {
    fn has_ui(&self) -> bool {
        self.subscribers.values().any(|s| s.role == Role::Ui)
    }

    fn upsert_session(&mut self, s: &Session, ts: &str) -> SessionKey {
        let key = session_key(s);
        let entry = self
            .sessions
            .entry(key.clone())
            .or_insert_with(|| SessionEntry {
                session: s.clone(),
                base: SessionState::Idle,
                last_event_at: ts.to_owned(),
                subagents: BTreeMap::new(),
                finished_agents: HashSet::new(),
                usage: None,
            });
        let cur = &mut entry.session;
        if !s.cwd.is_empty() {
            cur.cwd = s.cwd.clone();
        }
        if s.project.is_some() {
            cur.project = s.project.clone();
        }
        if s.branch.is_some() {
            cur.branch = s.branch.clone();
        }
        if s.terminal.is_some() {
            cur.terminal = s.terminal.clone();
        }
        if cur.project.is_none() {
            cur.project = Path::new(&cur.cwd)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
        }
        entry.last_event_at = ts.to_owned();
        key
    }

    fn view(&self, key: &SessionKey) -> Option<SessionView> {
        let e = self.sessions.get(key)?;
        let pending_state = self
            .pending
            .values()
            .filter(|p| session_key(&p.request.session) == *key)
            .map(|p| match p.request.kind {
                RequestKind::Permission => (3, SessionState::NeedsPermission),
                RequestKind::Question => (2, SessionState::Asking),
                RequestKind::Plan => (1, SessionState::PlanReview),
            })
            .max_by_key(|(rank, _)| *rank)
            .map(|(_, s)| s);
        let activity = (!e.subagents.is_empty() || e.usage.is_some()).then(|| Activity {
            subagents_running: u32::try_from(e.subagents.len()).unwrap_or(u32::MAX),
            tokens: e.usage,
        });
        Some(SessionView {
            session: e.session.clone(),
            state: pending_state.unwrap_or(e.base),
            last_event_at: e.last_event_at.clone(),
            activity,
        })
    }

    /// Records new token totals for a live session and tells subscribers.
    fn set_usage(&mut self, key: &SessionKey, total: TokenUsage) {
        let Some(e) = self.sessions.get_mut(key) else {
            return;
        };
        if e.usage == Some(total) {
            return;
        }
        e.usage = Some(total);
        self.broadcast_session(key);
    }

    fn snapshot(&self) -> Message {
        let mut sessions: Vec<SessionView> =
            self.sessions.keys().filter_map(|k| self.view(k)).collect();
        sessions.sort_by(|a, b| b.last_event_at.cmp(&a.last_event_at));
        let mut pending: Vec<&Pending> = self.pending.values().collect();
        pending.sort_by_key(|p| p.seq);
        Message::Snapshot {
            sessions,
            pending: pending.into_iter().map(|p| p.request.clone()).collect(),
        }
    }

    fn pending_of(&self, key: &SessionKey) -> Vec<String> {
        self.pending
            .iter()
            .filter(|(_, p)| session_key(&p.request.session) == *key)
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn broadcast(&mut self, msg: &Message) {
        self.subscribers
            .retain(|_, s| s.tx.send(msg.clone()).is_ok());
    }

    fn broadcast_session(&mut self, key: &SessionKey) {
        if let Some(session) = self.view(key) {
            self.broadcast(&Message::SessionUpdated { session });
        }
    }

    fn remember_resolved(&mut self, id: String) {
        self.resolved.push_back(id);
        if self.resolved.len() > RESOLVED_MEMORY {
            self.resolved.pop_front();
        }
    }

    /// Ends a pending request exactly once: tells the hook, the subscribers,
    /// and refreshes the session state.
    fn resolve(&mut self, id: &str, outcome: Outcome) -> bool {
        let Some(p) = self.pending.remove(id) else {
            return false;
        };
        for h in [&p.timer, &p.watcher].into_iter().flatten() {
            h.abort();
        }
        let (resolution, reason) = match &outcome {
            Outcome::Decided(d) => {
                let _ = p.hook.send(Message::Decision {
                    request_id: id.to_owned(),
                    decision: d.clone(),
                });
                let r = match d {
                    Decision::Allow { .. } => Resolution::Allowed,
                    Decision::Deny { .. } => Resolution::Denied,
                    Decision::Answer { .. } => Resolution::Answered,
                    Decision::Defer => Resolution::Deferred,
                };
                (r, None)
            }
            Outcome::Cancelled(reason) => {
                let _ = p.hook.send(Message::Cancel {
                    request_id: id.to_owned(),
                    reason: *reason,
                });
                (Resolution::Cancelled, Some(*reason))
            }
            Outcome::HookGone => (Resolution::Cancelled, None),
        };
        tracing::debug!(%id, ?resolution, ?reason, "resolved");
        self.remember_resolved(id.to_owned());
        self.broadcast(&Message::RequestResolved {
            request_id: id.to_owned(),
            resolution,
            reason,
        });
        self.broadcast_session(&session_key(&p.request.session));
        true
    }
}

fn session_key(s: &Session) -> SessionKey {
    (s.agent.clone(), s.id.clone())
}

fn decision_name(d: &Decision) -> &'static str {
    match d {
        Decision::Allow { .. } => "allow",
        Decision::Deny { .. } => "deny",
        Decision::Answer { .. } => "answer",
        Decision::Defer => "defer",
    }
}

fn type_name(m: &Message) -> String {
    serde_json::to_value(m)
        .ok()
        .and_then(|v| v.get("type").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "?".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use picket_protocol::{EventData, Permission};

    fn session(id: &str) -> Session {
        Session {
            agent: "claude".into(),
            id: id.into(),
            cwd: "/tmp/proj".into(),
            project: None,
            branch: None,
            terminal: None,
        }
    }

    fn perm(id: &str, sid: &str, cmd: &str) -> Request {
        Request {
            id: id.into(),
            ts: "2026-11-19T10:00:00.000Z".into(),
            session: session(sid),
            kind: RequestKind::Permission,
            timeout_ms: 60_000,
            permission: Some(Permission {
                tool: "Bash".into(),
                input: serde_json::json!({ "command": cmd }),
                summary: cmd.into(),
            }),
            question: None,
            plan: None,
            data: None,
        }
    }

    fn event(sid: &str, kind: EventKind, data: Option<EventData>) -> Event {
        Event {
            id: "e".into(),
            ts: "2026-11-19T10:00:01.000Z".into(),
            session: session(sid),
            kind,
            title: None,
            detail: None,
            data,
        }
    }

    fn started(cmd: &str, tu: &str) -> Option<EventData> {
        Some(EventData {
            tool: Some("Bash".into()),
            tool_use_id: Some(tu.into()),
            tool_input: Some(serde_json::json!({ "command": cmd })),
            ..Default::default()
        })
    }

    fn drain(rx: &mut mpsc::UnboundedReceiver<Message>) -> Vec<Message> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[tokio::test]
    async fn pairing_and_exact_match() {
        let d = Daemon::new();
        let (htx, mut hrx) = mpsc::unbounded_channel();
        // Two identical parallel calls: each request pairs with a distinct tool call.
        d.on_event(event("s", EventKind::ToolStarted, started("ls", "tu1")));
        d.on_event(event("s", EventKind::ToolStarted, started("ls", "tu2")));
        d.on_request(1, &htx, perm("r1", "s", "ls"));
        d.on_request(1, &htx, perm("r2", "s", "ls"));
        {
            let st = d.lock();
            let a = st.pending["r1"].tool_use_id.clone().unwrap();
            let b = st.pending["r2"].tool_use_id.clone().unwrap();
            assert_ne!(a, b);
            assert_eq!(
                st.view(&("claude".into(), "s".into())).unwrap().state,
                SessionState::NeedsPermission
            );
        }
        // An unrelated event never resolves anything.
        d.on_event(event("s", EventKind::ToolStarted, started("pwd", "tu3")));
        assert_eq!(d.lock().pending.len(), 2);
        let tu = d.lock().pending["r1"].tool_use_id.clone().unwrap();
        d.on_event(event("s", EventKind::ToolFinished, started("ls", &tu)));
        assert!(!d.lock().pending.contains_key("r1"));
        assert!(drain(&mut hrx).iter().any(|m| matches!(m,
            Message::Cancel { request_id, reason: CancelReason::ResolvedElsewhere } if request_id == "r1")));
        // Request first, tool-started later: pairs on arrival of the event.
        d.on_request(1, &htx, perm("r3", "t", "echo"));
        assert!(d.lock().pending["r3"].tool_use_id.is_none());
        d.on_event(event("t", EventKind::ToolStarted, started("echo", "tu9")));
        assert_eq!(d.lock().pending["r3"].tool_use_id.as_deref(), Some("tu9"));
    }

    #[tokio::test]
    async fn turn_level_and_responses() {
        let d = Daemon::new();
        let (htx, mut hrx) = mpsc::unbounded_channel();
        d.on_request(1, &htx, perm("r1", "s", "a"));
        d.on_request(1, &htx, perm("r2", "s", "b"));
        d.on_request(1, &htx, perm("r3", "other", "c"));
        let ack = d.on_response(
            "r3".into(),
            Decision::Allow {
                updated_input: None,
            },
        );
        assert!(matches!(ack, Message::Ack { .. }));
        let again = d.on_response("r3".into(), Decision::Deny { message: None });
        assert!(matches!(
            again,
            Message::Error {
                code: ErrorCode::AlreadyResolved,
                ..
            }
        ));
        let unknown = d.on_response("zz".into(), Decision::Defer);
        assert!(matches!(
            unknown,
            Message::Error {
                code: ErrorCode::UnknownRequest,
                ..
            }
        ));
        let wrong = d.on_response(
            "r1".into(),
            Decision::Answer {
                answers: Default::default(),
            },
        );
        assert!(matches!(
            wrong,
            Message::Error {
                code: ErrorCode::BadMessage,
                ..
            }
        ));

        d.on_event(event("s", EventKind::TurnDone, None));
        assert!(d.lock().pending.is_empty());
        let msgs = drain(&mut hrx);
        let cancels = msgs
            .iter()
            .filter(|m| matches!(m, Message::Cancel { .. }))
            .count();
        assert_eq!(cancels, 2);
        let st = d.lock();
        assert_eq!(
            st.view(&("claude".into(), "s".into())).unwrap().state,
            SessionState::Done
        );
        assert_eq!(
            st.sessions[&("claude".to_string(), "s".to_string())]
                .session
                .project
                .as_deref(),
            Some("proj")
        );
    }

    #[tokio::test]
    async fn blocking_kinds_defer_without_ui() {
        let d = Daemon::new();
        let (htx, mut hrx) = mpsc::unbounded_channel();
        let mut q = perm("q1", "s", "x");
        q.kind = RequestKind::Question;
        q.permission = None;
        // A ctl subscriber does not count as a UI.
        let (ctx, _crx) = mpsc::unbounded_channel();
        d.handle(9, &Role::Ctl, &ctx, Message::Subscribe);
        d.on_request(1, &htx, q.clone());
        assert!(matches!(
            drain(&mut hrx).as_slice(),
            [Message::Decision {
                decision: Decision::Defer,
                ..
            }]
        ));
        let (utx, _urx) = mpsc::unbounded_channel();
        d.handle(10, &Role::Ui, &utx, Message::Subscribe);
        q.id = "q2".into();
        d.on_request(1, &htx, q);
        assert!(d.lock().pending.contains_key("q2"));
        let allow = d.on_response(
            "q2".into(),
            Decision::Allow {
                updated_input: None,
            },
        );
        assert!(matches!(
            allow,
            Message::Error {
                code: ErrorCode::BadMessage,
                ..
            }
        ));
        d.disconnected(1);
        assert!(d.lock().pending.is_empty());
    }

    fn agent_event(sid: &str, kind: EventKind, agent: Option<&str>) -> Event {
        event(
            sid,
            kind,
            Some(EventData {
                agent_id: agent.map(str::to_owned),
                agent_type: agent.map(|_| "general-purpose".to_owned()),
                tool: Some("Bash".into()),
                ..Default::default()
            }),
        )
    }

    fn activity(d: &Daemon, sid: &str) -> Option<Activity> {
        d.lock()
            .view(&("claude".into(), sid.into()))
            .unwrap()
            .activity
    }

    #[tokio::test]
    async fn subagents_are_tracked_per_session() {
        let d = Daemon::new();
        let (utx, mut urx) = mpsc::unbounded_channel();
        d.handle(9, &Role::Ui, &utx, Message::Subscribe);
        d.on_event(event("s", EventKind::SessionStart, None));
        assert_eq!(activity(&d, "s"), None);

        d.on_event(agent_event("s", EventKind::SubagentStarted, Some("a1")));
        d.on_event(agent_event("s", EventKind::SubagentStarted, Some("a2")));
        // A tool call inside a running subagent does not count it twice.
        d.on_event(agent_event("s", EventKind::ToolStarted, Some("a1")));
        assert_eq!(activity(&d, "s").unwrap().subagents_running, 2);
        assert_eq!(activity(&d, "s").unwrap().tokens, None);

        // Subagent kinds update the session but are not sent as event-added.
        let msgs = drain(&mut urx);
        assert!(msgs.iter().any(|m| matches!(m,
            Message::SessionUpdated { session } if session.activity.as_ref().is_some_and(|a| a.subagents_running == 2))));
        assert!(!msgs.iter().any(|m| matches!(m,
            Message::EventAdded { event } if event.kind == EventKind::SubagentStarted)));

        // A late tool event of a finished subagent (SubagentHandback) does not revive it.
        d.on_event(agent_event("s", EventKind::SubagentFinished, Some("a1")));
        d.on_event(agent_event("s", EventKind::ToolFinished, Some("a1")));
        assert_eq!(activity(&d, "s").unwrap().subagents_running, 1);

        // Turn end: keep only the background subagents the agent says still run.
        let mut done = event("s", EventKind::TurnDone, None);
        done.data = Some(EventData {
            running_agents: Some(vec!["a2".into(), "bg".into()]),
            ..Default::default()
        });
        d.on_event(done);
        let a = activity(&d, "s").unwrap();
        assert_eq!(a.subagents_running, 2);
        // A turn end that reports nothing leaves the set alone.
        d.on_event(event("s", EventKind::TurnDone, None));
        assert_eq!(activity(&d, "s").unwrap().subagents_running, 2);
        // An empty list clears it; no activity is left to show.
        let mut done = event("s", EventKind::TurnDone, None);
        done.data = Some(EventData {
            running_agents: Some(vec![]),
            ..Default::default()
        });
        d.on_event(done);
        assert_eq!(activity(&d, "s"), None);
        // A subagent first seen through a tool event (started before the daemon) counts.
        d.on_event(agent_event("t", EventKind::ToolStarted, Some("early")));
        assert_eq!(activity(&d, "t").unwrap().subagents_running, 1);
    }

    #[tokio::test]
    async fn usage_is_read_from_claude_transcripts() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("S.jsonl");
        let line = |id: &str, out: u64| {
            format!(
                r#"{{"type":"assistant","message":{{"id":"{id}","usage":{{"input_tokens":3,"output_tokens":{out},"cache_read_input_tokens":100,"cache_creation_input_tokens":50}}}}}}"#
            ) + "\n"
        };
        std::fs::write(&main, line("m1", 10) + &line("m1", 10)).unwrap();
        let sub = dir.path().join("S").join("subagents");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("agent-x.jsonl"), line("m2", 5)).unwrap();

        let d = Daemon::new();
        let with_transcript = |kind| {
            let mut ev = event("s", kind, None);
            ev.data = Some(EventData {
                transcript_path: Some(main.to_str().unwrap().into()),
                ..Default::default()
            });
            ev
        };
        d.on_event(with_transcript(EventKind::PromptSubmitted));
        let tokens = wait_for_tokens(&d, |t| t.output == 15).await;
        assert_eq!(
            tokens,
            TokenUsage {
                input: 6,
                output: 15,
                cache_read: 200,
                cache_write: 100,
                thinking: 0
            }
        );

        // New lines are picked up on the next event.
        {
            use std::io::Write as _;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&main)
                .unwrap();
            f.write_all(line("m3", 7).as_bytes()).unwrap();
        }
        d.on_event(with_transcript(EventKind::ToolFinished));
        wait_for_tokens(&d, |t| t.output == 22).await;

        // Ending the session stops its worker.
        d.on_event(with_transcript(EventKind::SessionEnd));
        assert!(d.lock().usage_workers.is_empty());

        // Other agents show no tokens: their transcripts are not a stable interface.
        let mut ev = with_transcript(EventKind::PromptSubmitted);
        ev.session.agent = "codex".into();
        d.on_event(ev);
        assert!(d.lock().usage_workers.is_empty());
    }

    async fn wait_for_tokens(d: &Daemon, ok: impl Fn(&TokenUsage) -> bool) -> TokenUsage {
        for _ in 0..100 {
            if let Some(t) = activity(d, "s").and_then(|a| a.tokens)
                && ok(&t)
            {
                return t;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("tokens never arrived: {:?}", activity(d, "s"));
    }

    fn question(id: &str) -> Request {
        Request {
            kind: RequestKind::Question,
            timeout_ms: 120_000,
            permission: None,
            question: Some(picket_protocol::QuestionSet { questions: vec![] }),
            ..perm(id, "q", "")
        }
    }

    #[tokio::test]
    async fn question_wait_caps_and_zero_defers() {
        let (utx, mut urx) = mpsc::unbounded_channel();
        let (htx, mut hrx) = mpsc::unbounded_channel();

        // With a UI watching, the 120 s question is capped to the 30 s default.
        let d = Daemon::new();
        d.handle(9, &Role::Ui, &utx, Message::Subscribe);
        d.on_request(1, &htx, question("q1"));
        assert_eq!(d.lock().pending["q1"].request.timeout_ms, 30_000);
        assert!(drain(&mut hrx).is_empty(), "hook keeps waiting");
        assert!(drain(&mut urx).iter().any(|m| matches!(m,
            Message::RequestAdded { request } if request.timeout_ms == 30_000)));

        // A wait of 0 sends questions straight back to the terminal, even with a UI.
        let d = Daemon::with_question_wait(Duration::ZERO);
        d.handle(9, &Role::Ui, &utx, Message::Subscribe);
        d.on_request(1, &htx, question("q2"));
        assert!(matches!(
            drain(&mut hrx).as_slice(),
            [Message::Decision {
                decision: Decision::Defer,
                ..
            }]
        ));
        assert!(!d.lock().pending.contains_key("q2"));

        // Permissions are never capped: the terminal stays usable while they wait.
        d.on_request(1, &htx, perm("p1", "s", "ls"));
        assert_eq!(d.lock().pending["p1"].request.timeout_ms, 60_000);
    }
}
