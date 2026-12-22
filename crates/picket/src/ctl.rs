//! `picket ctl`: a scriptable client (list, watch, answer) and `picket doctor`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, bail};
use picket_ipc::Connection;
use picket_protocol::{
    ClientInfo, Decision, Message, PROTOCOL, Request, Role, SessionView, encode_line,
};

/// How long a one-shot command waits for the daemon.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// Flags of `ctl answer`. Exactly one decision form is given.
#[derive(Debug, Clone, clap::Args)]
#[group(required = true, multiple = false, id = "decision")]
pub struct AnswerArgs {
    /// Allow the tool call (permission or plan).
    #[arg(long)]
    pub allow: bool,
    /// Deny, optionally with --message.
    #[arg(long)]
    pub deny: bool,
    /// Pick this option label for every question (repeat for multi-select).
    #[arg(long, value_name = "LABEL")]
    pub choice: Vec<String>,
    /// Free-text answer for every question.
    #[arg(long, value_name = "TEXT")]
    pub text: Option<String>,
    /// Answer one question: "QUESTION=LABEL" (repeatable).
    #[arg(long, value_name = "QUESTION=LABEL")]
    pub answer: Vec<String>,
    /// Answer in the terminal instead (the hook prints nothing).
    #[arg(long)]
    pub defer: bool,
}

/// Opens a handshaken connection with the given role.
pub async fn connect(socket: &Path, role: Role) -> anyhow::Result<Connection> {
    let mut conn = Connection::connect(socket)
        .await
        .with_context(|| format!("daemon not reachable at {}", socket.display()))?;
    conn.send(&Message::Hello {
        protocol: PROTOCOL.into(),
        role,
        client: ClientInfo {
            name: "picket-ctl".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
    })
    .await?;
    match recv(&mut conn).await? {
        Message::Welcome { .. } => Ok(conn),
        Message::Error { message, .. } => bail!("daemon refused the connection: {message}"),
        other => bail!("unexpected reply to hello: {other:?}"),
    }
}

async fn recv(conn: &mut Connection) -> anyhow::Result<Message> {
    tokio::time::timeout(REPLY_TIMEOUT, conn.recv())
        .await
        .context("daemon did not reply in time")??
        .context("daemon closed the connection")
}

async fn snapshot(conn: &mut Connection) -> anyhow::Result<(Vec<SessionView>, Vec<Request>)> {
    conn.send(&Message::List).await?;
    loop {
        if let Message::Snapshot { sessions, pending } = recv(conn).await? {
            return Ok((sessions, pending));
        }
    }
}

/// `ctl list [--json]`.
pub async fn list(socket: &Path, json: bool) -> anyhow::Result<()> {
    let mut conn = connect(socket, Role::Ctl).await?;
    let (sessions, pending) = snapshot(&mut conn).await?;
    let mut out = std::io::stdout().lock();
    if json {
        let msg = Message::Snapshot { sessions, pending };
        out.write_all(encode_line(&msg).as_bytes())?;
        return Ok(());
    }
    writeln!(out, "SESSIONS ({})", sessions.len())?;
    for s in &sessions {
        let state = serde_json::to_value(s.state)?;
        writeln!(
            out,
            "  {:<8} {:<38} {:<18} {:<17} {}{}",
            s.session.agent,
            s.session.id,
            s.session.project.as_deref().unwrap_or("-"),
            state.as_str().unwrap_or("?"),
            s.last_event_at,
            s.activity.as_ref().map(activity).unwrap_or_default()
        )?;
    }
    writeln!(out, "PENDING ({})", pending.len())?;
    for r in &pending {
        let kind = serde_json::to_value(r.kind)?;
        writeln!(
            out,
            "  {} {:<10} {}/{} {}",
            r.id,
            kind.as_str().unwrap_or("?"),
            r.session.agent,
            r.session.id,
            describe(r)
        )?;
    }
    Ok(())
}

/// `  2 subagents · tokens in 8 out 577 (thinking 289) cache read 96737 write 81277`
fn activity(a: &picket_protocol::Activity) -> String {
    let mut parts = Vec::new();
    if a.subagents_running > 0 {
        let n = a.subagents_running;
        parts.push(format!("{n} subagent{}", if n == 1 { "" } else { "s" }));
    }
    if let Some(t) = &a.tokens {
        parts.push(format!(
            "tokens in {} out {} (thinking {}) cache read {} write {}",
            t.input, t.output, t.thinking, t.cache_read, t.cache_write
        ));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("  {}", parts.join(" · "))
    }
}

fn describe(r: &Request) -> String {
    if let Some(p) = &r.permission {
        return p.summary.clone();
    }
    if let Some(q) = &r.question {
        return q
            .questions
            .iter()
            .map(|q| q.question.as_str())
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(p) = &r.plan {
        return p.markdown.lines().next().unwrap_or("").to_owned();
    }
    String::new()
}

/// `ctl watch [--as-ui]`: prints every message after `welcome`, one per line, until EOF.
pub async fn watch(socket: &Path, as_ui: bool) -> anyhow::Result<()> {
    let role = if as_ui { Role::Ui } else { Role::Ctl };
    let mut conn = connect(socket, role).await?;
    conn.send(&Message::Subscribe).await?;
    let mut out = std::io::stdout();
    while let Some(msg) = conn.recv().await? {
        if out.write_all(encode_line(&msg).as_bytes()).is_err() || out.flush().is_err() {
            break; // stdout closed
        }
    }
    Ok(())
}

/// `ctl answer <requestId> …`: sends a response and waits for `ack`.
pub async fn answer(
    socket: &Path,
    request_id: &str,
    args: &AnswerArgs,
    message: Option<&str>,
) -> anyhow::Result<()> {
    let mut conn = connect(socket, Role::Ctl).await?;
    let decision = build_decision(&mut conn, request_id, args, message).await?;
    conn.send(&Message::Response {
        request_id: request_id.into(),
        decision,
    })
    .await?;
    loop {
        match recv(&mut conn).await? {
            Message::Ack { request_id: id } if id == request_id => return Ok(()),
            Message::Error { code, message, .. } => {
                let code = serde_json::to_value(code)?;
                bail!("{}: {message}", code.as_str().unwrap_or("error"))
            }
            _ => {}
        }
    }
}

async fn build_decision(
    conn: &mut Connection,
    request_id: &str,
    a: &AnswerArgs,
    message: Option<&str>,
) -> anyhow::Result<Decision> {
    if a.allow {
        return Ok(Decision::Allow {
            updated_input: None,
        });
    }
    if a.deny {
        return Ok(Decision::Deny {
            message: message.map(str::to_owned),
        });
    }
    if a.defer {
        return Ok(Decision::Defer);
    }
    let mut answers = BTreeMap::new();
    if !a.answer.is_empty() {
        for pair in &a.answer {
            let (q, label) = pair
                .rsplit_once('=')
                .with_context(|| format!("--answer {pair:?} is not QUESTION=LABEL"))?;
            answers
                .entry(q.to_owned())
                .and_modify(|v: &mut String| {
                    v.push_str(", ");
                    v.push_str(label);
                })
                .or_insert_with(|| label.to_owned());
        }
        return Ok(Decision::Answer { answers });
    }
    // --choice / --text apply to every question of the request.
    let value = match &a.text {
        Some(t) => t.clone(),
        None => a.choice.join(", "),
    };
    let (_, pending) = snapshot(conn).await?;
    let req = pending
        .iter()
        .find(|r| r.id == request_id)
        .with_context(|| format!("unknown-request: no pending request {request_id}"))?;
    let questions = req
        .question
        .as_ref()
        .with_context(|| format!("request {request_id} is not a question"))?;
    for q in &questions.questions {
        answers.insert(q.question.clone(), value.clone());
    }
    Ok(Decision::Answer { answers })
}

/// `picket doctor`: installer report plus daemon reachability.
pub async fn doctor(socket: &Path) -> String {
    let mut report = crate::install::doctor_report();
    if !report.ends_with('\n') {
        report.push('\n');
    }
    report.push_str(&format!("socket: {}\n", socket.display()));
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(socket) {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        let note = if mode == 0o600 { "ok" } else { "expected 600" };
        report.push_str(&format!("socket mode: {mode:o} ({note})\n"));
    }
    let reach = async {
        let mut conn = connect(socket, Role::Ctl).await?;
        snapshot(&mut conn).await
    };
    match reach.await {
        Ok((sessions, pending)) => report.push_str(&format!(
            "daemon: reachable ({} sessions, {} pending)\n",
            sessions.len(),
            pending.len()
        )),
        Err(e) => report.push_str(&format!("daemon: NOT reachable ({e:#})\n")),
    }
    report
}
