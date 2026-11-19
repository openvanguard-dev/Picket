//! `picket hook <agent> <AgentEventName>`: the short-lived client an agent runs.
//!
//! Fail open (`spec/protocol.md` §5 rule 1): any error, a missing daemon, a
//! `cancel`, a `defer` or a timeout prints nothing. The caller always exits 0.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use picket_ipc::Connection;
use picket_protocol::{ClientInfo, Decision, ErrorCode, Message, PROTOCOL, Role, Terminal};

use crate::agent::{self, HookContext, HookOutcome};

/// Extra wait on top of `timeoutMs`, so the daemon's own timeout (and `cancel`) wins.
const WAIT_MARGIN: Duration = Duration::from_millis(1000);
/// Budget for the best-effort tty lookup.
const TTY_LOOKUP: Duration = Duration::from_millis(200);

/// Runs the hook. Never fails: errors are logged (only with `PICKET_LOG`) and swallowed.
pub async fn run(agent: &str, event: &str, socket: &Path) {
    match try_run(agent, event, socket).await {
        Ok(Some(out)) => {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
        }
        Ok(None) => {}
        Err(e) => tracing::debug!(error = %e, "hook failed open"),
    }
}

async fn try_run(agent: &str, event: &str, socket: &Path) -> anyhow::Result<Option<String>> {
    // Connect first: with no daemon we must exit fast, before any slow work.
    let mut conn = Connection::connect(socket).await?;

    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let payload: serde_json::Value = serde_json::from_str(&input)?;
    let ctx = HookContext {
        new_id: uuid::Uuid::new_v4().to_string(),
        now: crate::util::now_rfc3339(),
        terminal: terminal_info().await,
    };

    let hello = Message::Hello {
        protocol: PROTOCOL.into(),
        role: Role::Hook,
        client: ClientInfo {
            name: "picket-hook".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
    };
    match agent::parse_hook(agent, event, &payload, &ctx)? {
        HookOutcome::Ignore => Ok(None),
        HookOutcome::Event(ev) => {
            conn.send(&hello).await?;
            conn.send(&Message::Event(ev)).await?;
            Ok(None)
        }
        HookOutcome::Request(req) => {
            conn.send(&hello).await?;
            conn.send(&Message::Request(req.clone())).await?;
            let budget = Duration::from_millis(req.timeout_ms) + WAIT_MARGIN;
            let decision = tokio::time::timeout(budget, wait_for(&mut conn, &req.id)).await??;
            tracing::debug!(?decision, "hook finished");
            Ok(decision.and_then(|d| agent::render(agent, &req, &d)))
        }
    }
}

/// Waits for this request's `decision`; `None` on `cancel`, EOF or a fatal error.
async fn wait_for(conn: &mut Connection, id: &str) -> anyhow::Result<Option<Decision>> {
    while let Some(msg) = conn.recv().await? {
        match msg {
            Message::Decision {
                request_id,
                decision,
            } if request_id == id => return Ok(Some(decision)),
            Message::Cancel { request_id, reason } if request_id == id => {
                tracing::debug!(?reason, "cancelled");
                return Ok(None);
            }
            Message::Error {
                code, request_id, ..
            } if code == ErrorCode::VersionMismatch || request_id.as_deref() == Some(id) => {
                return Ok(None);
            }
            _ => {}
        }
    }
    Ok(None)
}

/// Best-effort terminal info: app from the environment, the agent's pid
/// (our parent) and its tty.
async fn terminal_info() -> Option<Terminal> {
    let app = ["TERM_PROGRAM", "__CFBundleIdentifier"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    #[cfg(unix)]
    let pid = Some(std::os::unix::process::parent_id());
    #[cfg(not(unix))]
    let pid: Option<u32> = None;
    let tty = match pid {
        Some(p) => tokio::time::timeout(TTY_LOOKUP, tty_of(p))
            .await
            .ok()
            .flatten(),
        None => None,
    };
    Some(Terminal { app, tty, pid })
}

async fn tty_of(pid: u32) -> Option<String> {
    let out = tokio::process::Command::new("ps")
        .args(["-o", "tty=", "-p", &pid.to_string()])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if name.is_empty() || name.starts_with('?') {
        return None;
    }
    Some(if name.starts_with("/dev/") {
        name
    } else {
        format!("/dev/{name}")
    })
}
