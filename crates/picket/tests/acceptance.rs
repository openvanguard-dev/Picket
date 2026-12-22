//! Acceptance tests F1–F9 (`docs/design-plan.md`), plus F10 (subagents and token
//! usage), against the real binary.

mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::{Duration, Instant};

use common::*;
use picket_ipc::Connection;
use picket_protocol::*;
use serde_json::{Value, json};

#[test]
fn f1_turn_done_reaches_watchers() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(false);
    let (code, out) = env
        .hook("SessionStart", &fixture("session-start.json"))
        .finish();
    assert_eq!((code, out.as_str()), (0, ""));
    let (code, out) = env.hook("Stop", &fixture("stop.json")).finish();
    assert_eq!((code, out.as_str()), (0, ""));

    let ev = w.expect("turn-done", |m| {
        m["type"] == "event-added" && m["event"]["kind"] == "turn-done"
    });
    assert_eq!(
        ev["event"]["session"]["id"],
        "ff2a135c-51e2-49c8-a019-49e9226e3cd8"
    );
    assert!(
        ev["event"]["data"]["message"]
            .as_str()
            .unwrap()
            .starts_with("You picked blue")
    );
    let s = w.expect("session done", |m| {
        m["type"] == "session-updated" && m["session"]["state"] == "done"
    });
    assert_eq!(s["session"]["project"], "proj");
    assert_eq!(env.list()["sessions"][0]["state"], "done");
}

fn permission_round_trip(flags: &[&str]) -> (Value, Env) {
    let env = Env::new();
    let d = env.daemon();
    let mut w = env.watch(true);
    let hook = env.hook(
        "PermissionRequest",
        &fixture("permission-request-bash.json"),
    );
    let req = w.request_added();
    assert_eq!(req["kind"], "permission");
    assert_eq!(req["timeoutMs"], 600_000);
    let id = req["id"].as_str().unwrap().to_owned();
    assert_eq!(env.list()["sessions"][0]["state"], "needs-permission");

    let ans = env.answer(&id, flags);
    assert!(
        ans.status.success(),
        "{}",
        String::from_utf8_lossy(&ans.stderr)
    );
    let (code, out) = hook.finish();
    assert_eq!(code, 0);

    // First response wins; a second one is rejected.
    let again = env.answer(&id, &["--allow"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("already-resolved"));
    let unknown = env.answer("nope", &["--allow"]);
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown-request"));
    assert_eq!(env.list()["pending"], json!([]));
    drop(d);
    (json(&out), env)
}

#[test]
fn f2_permission_allow() {
    let (out, _) = permission_round_trip(&["--allow"]);
    assert_eq!(out, fixture("expected-output/permission-allow.json"));
}

#[test]
fn f3_permission_deny_with_message() {
    let (out, _) = permission_round_trip(&["--deny", "--message", "Denied from Picket spike"]);
    assert_eq!(out, fixture("expected-output/permission-deny.json"));
}

/// Runs an AskUserQuestion hook with a UI present and answers it with `flags`.
fn ask(payload: Value, flags: &[&str]) -> Value {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);
    let hook = env.hook("PreToolUse", &payload);
    let req = w.request_added();
    assert_eq!(req["kind"], "question");
    // The daemon caps the 120 s question wait to its default 30 s (--question-wait).
    assert_eq!(req["timeoutMs"], 30_000);
    assert_eq!(env.list()["sessions"][0]["state"], "asking");
    let ans = env.answer(req["id"].as_str().unwrap(), flags);
    assert!(
        ans.status.success(),
        "{}",
        String::from_utf8_lossy(&ans.stderr)
    );
    let (code, out) = hook.finish();
    assert_eq!(code, 0);
    json(&out)
}

#[test]
fn f4_ask_user_question_single() {
    let out = ask(
        fixture("pre-tool-use-askuserquestion.json"),
        &["--choice", "blue"],
    );
    assert_eq!(out, fixture("expected-output/askuserquestion-answer.json"));
    let out = ask(
        fixture("pre-tool-use-askuserquestion.json"),
        &["--answer", "Which color should the file contain?=blue"],
    );
    assert_eq!(out, fixture("expected-output/askuserquestion-answer.json"));
}

#[test]
fn f4_ask_user_question_multi_select_and_other() {
    let mut p = fixture("pre-tool-use-askuserquestion.json");
    p["tool_input"]["questions"][0]["multiSelect"] = json!(true);
    let out = ask(p.clone(), &["--choice", "red", "--choice", "blue"]);
    let q = "Which color should the file contain?";
    assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "allow");
    assert_eq!(
        out["hookSpecificOutput"]["updatedInput"]["answers"][q],
        "red, blue"
    );
    assert_eq!(
        out["hookSpecificOutput"]["updatedInput"]["questions"],
        p["tool_input"]["questions"]
    );
    let out = ask(p, &["--text", "green, please"]);
    assert_eq!(
        out["hookSpecificOutput"]["updatedInput"]["answers"][q],
        "green, please"
    );
}

#[test]
fn question_defers_immediately_without_ui() {
    let env = Env::new();
    let _d = env.daemon();
    // A plain ctl watcher is not a UI.
    let mut w = env.watch(false);
    let start = Instant::now();
    let (code, out) = env
        .hook("PreToolUse", &fixture("pre-tool-use-askuserquestion.json"))
        .finish();
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(start.elapsed() < Duration::from_secs(3));
    let id = w.request_added()["id"].as_str().unwrap().to_owned();
    assert_eq!(w.resolved(&id)["resolution"], "deferred");
    assert_eq!(env.list()["pending"], json!([]));
}

/// A raw protocol client acting as a hook (used for codex and short timeouts).
async fn raw_hook(sock: std::path::PathBuf, req: Request) -> Message {
    let mut c = Connection::connect(&sock).await.unwrap();
    c.send(&Message::Hello {
        protocol: PROTOCOL.into(),
        role: Role::Hook,
        client: ClientInfo {
            name: "test".into(),
            version: "0".into(),
        },
    })
    .await
    .unwrap();
    c.send(&Message::Request(req)).await.unwrap();
    loop {
        match c.recv().await.unwrap().unwrap() {
            Message::Welcome { .. } => {}
            m => return m,
        }
    }
}

fn raw_permission(id: &str, agent: &str, session: &str, cmd: &str, timeout_ms: u64) -> Request {
    Request {
        id: id.into(),
        ts: "2026-11-19T10:00:00.000Z".into(),
        session: Session {
            agent: agent.into(),
            id: session.into(),
            cwd: "/tmp/codex-proj".into(),
            project: None,
            branch: None,
            terminal: None,
        },
        kind: RequestKind::Permission,
        timeout_ms,
        permission: Some(Permission {
            tool: "shell".into(),
            input: json!({ "command": cmd }),
            summary: format!("Run: {cmd}"),
        }),
        question: None,
        plan: None,
        data: None,
    }
}

#[test]
fn f5_ten_parallel_requests_answered_out_of_order() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);
    let sessions = ["sess-a", "sess-b", "sess-c"];

    // 8 Claude hooks over 3 sessions + 2 raw "codex" clients.
    let mut hooks = Vec::new();
    for i in 0..8 {
        let mut p = fixture("permission-request-bash.json");
        p["session_id"] = json!(sessions[i % 3]);
        p["tool_input"]["command"] = json!(format!("echo claude-{i}"));
        hooks.push((
            format!("echo claude-{i}"),
            env.hook("PermissionRequest", &p),
        ));
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let codex: Vec<_> = (0..2)
        .map(|i| {
            let req = raw_permission(
                &format!("codex-req-{i}"),
                "codex",
                sessions[i],
                &format!("echo codex-{i}"),
                600_000,
            );
            rt.spawn(raw_hook(env.sock.clone(), req))
        })
        .collect();

    // Map command → request id from the UI stream.
    let mut ids = std::collections::HashMap::new();
    for _ in 0..10 {
        let r = w.request_added();
        let cmd = r["permission"]["input"]["command"]
            .as_str()
            .unwrap()
            .to_owned();
        ids.insert(cmd, r["id"].as_str().unwrap().to_owned());
    }
    assert_eq!(ids.len(), 10);
    let snap = env.list();
    assert_eq!(snap["pending"].as_array().unwrap().len(), 10);
    assert_eq!(snap["sessions"].as_array().unwrap().len(), 5); // 3 claude + 2 codex

    // Answer in a scrambled order; even → allow, odd → deny with the command as message.
    let mut order: Vec<String> = ids.keys().cloned().collect();
    order.sort_by_key(|c| c.chars().rev().collect::<String>());
    order.reverse();
    let allow = |cmd: &str| cmd.ends_with(['0', '2', '4', '6']);
    for cmd in &order {
        let flags: Vec<&str> = if allow(cmd) {
            vec!["--allow"]
        } else {
            vec!["--deny", "--message", cmd]
        };
        let out = env.answer(&ids[cmd], &flags);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    for (cmd, hook) in hooks {
        let (code, out) = hook.finish();
        assert_eq!(code, 0);
        let out = json(&out);
        if allow(&cmd) {
            assert_eq!(
                out,
                fixture("expected-output/permission-allow.json"),
                "{cmd}"
            );
        } else {
            assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "deny");
            assert_eq!(
                out["hookSpecificOutput"]["decision"]["message"],
                cmd.as_str()
            );
        }
    }
    for (i, h) in codex.into_iter().enumerate() {
        let msg = rt.block_on(h).unwrap();
        let cmd = format!("echo codex-{i}");
        let Message::Decision {
            request_id,
            decision,
        } = msg
        else {
            panic!("codex {i}: {msg:?}")
        };
        assert_eq!(request_id, format!("codex-req-{i}"));
        match decision {
            Decision::Allow { .. } => assert!(allow(&cmd)),
            Decision::Deny { message } => assert_eq!(message.as_deref(), Some(cmd.as_str())),
            d => panic!("{d:?}"),
        }
    }
    assert_eq!(env.list()["pending"], json!([]));
}

#[test]
fn f6_no_daemon_fails_open_fast() {
    let env = Env::new();
    let payload = fixture("permission-request-bash.json");
    // Warm-up: the first exec of a fresh binary can be slowed by macOS security scans.
    let _ = env.hook("PermissionRequest", &payload).finish();
    let start = Instant::now();
    let (code, out) = env.hook("PermissionRequest", &payload).finish();
    let took = start.elapsed();
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(took < Duration::from_millis(100), "took {took:?}");

    // Bad arguments and garbage input also exit 0 silently.
    let out = env.cmd(&["hook"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    let _d = env.daemon();
    let mut c = env
        .cmd(&["hook", "claude", "PermissionRequest"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(b"not json").unwrap();
    let out = c.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
}

#[test]
fn f7_timeout_cancels_and_removes_request() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let start = Instant::now();
    let msg = rt.block_on(raw_hook(
        env.sock.clone(),
        raw_permission("t1", "claude", "s1", "sleep", 500),
    ));
    let took = start.elapsed();
    assert_eq!(
        msg,
        Message::Cancel {
            request_id: "t1".into(),
            reason: CancelReason::Timeout
        }
    );
    assert!(
        took >= Duration::from_millis(450) && took < Duration::from_secs(3),
        "{took:?}"
    );
    let r = w.resolved("t1");
    assert_eq!(
        (r["resolution"].as_str(), r["reason"].as_str()),
        (Some("cancelled"), Some("timeout"))
    );
    assert_eq!(env.list()["pending"], json!([]));
}

#[test]
fn f8_hook_killed_cancels_request() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);
    let mut hook = env.hook(
        "PermissionRequest",
        &fixture("permission-request-bash.json"),
    );
    let id = w.request_added()["id"].as_str().unwrap().to_owned();
    hook.child.kill().unwrap();
    let _ = hook.child.wait();
    let r = w.resolved(&id);
    assert_eq!(r["resolution"], "cancelled");
    assert_eq!(env.list()["pending"], json!([]));
}

#[test]
fn f8_transcript_watcher_resolves_terminal_answer_and_turn_done_clears() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);
    let transcript = env.dir.path().join("SESSION.jsonl");
    std::fs::write(
        &transcript,
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
    )
    .unwrap();
    let tp = json!(transcript.to_str().unwrap());

    // PreToolUse (tool-started with tool_use_id), then the PermissionRequest for the same call.
    let pre = with(
        fixture("pre-tool-use-write.json"),
        &[("transcript_path", tp.clone())],
    );
    let tool_use_id = pre["tool_use_id"].as_str().unwrap().to_owned();
    assert_eq!(env.hook("PreToolUse", &pre).finish(), (0, String::new()));
    w.expect("tool-started", |m| {
        m["type"] == "event-added" && m["event"]["kind"] == "tool-started"
    });
    let perm = with(
        fixture("permission-request-write.json"),
        &[("transcript_path", tp.clone())],
    );
    let mut hook = env.hook("PermissionRequest", &perm);
    let id = w.request_added()["id"].as_str().unwrap().to_owned();

    // Nothing happens while the transcript has no result for this call.
    std::thread::sleep(Duration::from_millis(1200));
    assert!(hook.is_running());

    // The user answers "No" in the terminal: Claude writes a tool_result.
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&transcript)
        .unwrap();
    writeln!(
        f,
        "{}",
        json!({"type": "user", "message": {"role": "user", "content": [{
            "type": "tool_result", "tool_use_id": tool_use_id, "is_error": true,
            "content": "The user doesn't want to proceed with this tool use."}]}})
    )
    .unwrap();
    drop(f);
    let r = w.resolved(&id);
    assert_eq!(r["resolution"], "cancelled");
    assert_eq!(r["reason"], "resolved-elsewhere");
    assert_eq!(hook.finish(), (0, String::new()));

    // Turn-level: a Stop resolves every pending request of the session.
    let mut p2 = perm.clone();
    p2["tool_input"]["content"] = json!("red\n");
    let hook2 = env.hook("PermissionRequest", &p2);
    let id2 = w.request_added()["id"].as_str().unwrap().to_owned();
    assert_eq!(
        env.hook("Stop", &fixture("stop.json")).finish(),
        (0, String::new())
    );
    let r = w.resolved(&id2);
    assert_eq!(r["reason"], "resolved-elsewhere");
    assert_eq!(hook2.finish(), (0, String::new()));
    let s = env.list();
    assert_eq!(s["pending"], json!([]));
    assert_eq!(s["sessions"][0]["state"], "done");
}

#[test]
fn f9_socket_is_private_and_no_tcp() {
    let env = Env::new();
    let d = env.daemon();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&env.sock), 0o600);
    assert_eq!(mode(&env.home), 0o700);
    let out = Command::new("lsof")
        .args(["-n", "-P", "-a", "-i", "-p", &d.pid().to_string()])
        .output()
        .expect("lsof is available on macOS");
    // lsof exits 1 when nothing matches; what matters is that no inet socket is listed.
    assert!(
        out.stdout.is_empty(),
        "daemon has inet sockets:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn shutdown_cancels_hooks_and_removes_socket() {
    let env = Env::new();
    let mut d = env.daemon();
    let mut w = env.watch(true);
    let hook = env.hook(
        "PermissionRequest",
        &fixture("permission-request-bash.json"),
    );
    w.request_added();
    let st = Command::new("kill")
        .args(["-TERM", &d.pid().to_string()])
        .status()
        .unwrap();
    assert!(st.success());
    assert_eq!(hook.finish(), (0, String::new()));
    let start = Instant::now();
    while d.child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < T, "daemon did not exit");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!env.sock.exists(), "socket removed on shutdown");
}

#[test]
fn version_mismatch_and_bad_messages() {
    let env = Env::new();
    let _d = env.daemon();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut c = Connection::connect(&env.sock).await.unwrap();
        c.send(&Message::Hello {
            protocol: "picket/9.0".into(),
            role: Role::Ui,
            client: ClientInfo {
                name: "t".into(),
                version: "0".into(),
            },
        })
        .await
        .unwrap();
        let m = c.recv().await.unwrap().unwrap();
        assert!(matches!(
            m,
            Message::Error {
                code: ErrorCode::VersionMismatch,
                ..
            }
        ));
        assert!(c.recv().await.unwrap().is_none(), "closed after mismatch");

        let mut c = Connection::connect(&env.sock).await.unwrap();
        c.send(&Message::Hello {
            protocol: PROTOCOL.into(),
            role: Role::Ctl,
            client: ClientInfo {
                name: "t".into(),
                version: "0".into(),
            },
        })
        .await
        .unwrap();
        assert!(matches!(
            c.recv().await.unwrap(),
            Some(Message::Welcome { .. })
        ));
        // A ctl client may not send requests; the connection survives.
        c.send(&Message::Request(raw_permission(
            "x", "claude", "s", "ls", 1000,
        )))
        .await
        .unwrap();
        assert!(matches!(
            c.recv().await.unwrap(),
            Some(Message::Error {
                code: ErrorCode::BadMessage,
                ..
            })
        ));
        c.send(&Message::List).await.unwrap();
        assert!(matches!(
            c.recv().await.unwrap(),
            Some(Message::Snapshot { .. })
        ));
    });
}

#[test]
fn doctor_reports_reachability() {
    let env = Env::new();
    let out = env.cmd(&["doctor"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("daemon: NOT reachable"));
    let _d = env.daemon();
    let out = env.cmd(&["doctor"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.contains("daemon: reachable (0 sessions, 0 pending)"),
        "{text}"
    );
    assert!(text.contains("socket mode: 600"), "{text}");
}

/// F10 (read-only insight): subagents and token usage show in the session's
/// `activity`, from recorded Claude 2.1.353 payloads and transcripts.
#[test]
fn f10_subagents_and_token_usage() {
    let env = Env::new();
    let _d = env.daemon();
    let mut w = env.watch(true);

    // A copy of the recorded transcripts: SESSION.jsonl + SESSION/subagents/agent-*.jsonl.
    let src = fixtures_353().join("transcript");
    let dst = env.dir.path().join("t");
    let sub = dst.join("SESSION").join("subagents");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::copy(src.join("SESSION.jsonl"), dst.join("SESSION.jsonl")).unwrap();
    for e in std::fs::read_dir(src.join("SESSION").join("subagents")).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), sub.join(e.file_name())).unwrap();
    }
    let tp = json!(dst.join("SESSION.jsonl").to_str().unwrap());
    let send = |name: &str, event: &str| {
        let payload = with(fixture_353(name), &[("transcript_path", tp.clone())]);
        assert_eq!(env.hook(event, &payload).finish(), (0, String::new()));
    };

    send("subagent-start.json", "SubagentStart");
    let m = w.expect("one subagent with tokens", |m| {
        m["type"] == "session-updated"
            && m["session"]["activity"]["subagentsRunning"] == 1
            && m["session"]["activity"]["tokens"].is_object()
    });
    // Main transcript plus the subagent's, each response counted once.
    assert_eq!(
        m["session"]["activity"]["tokens"],
        json!({"input": 8, "output": 577, "cacheRead": 96737, "cacheWrite": 81277, "thinking": 289})
    );

    send("subagent-stop.json", "SubagentStop");
    w.expect("subagent finished", |m| {
        m["type"] == "session-updated" && m["session"]["activity"]["subagentsRunning"] == 0
    });

    // A turn ends while a background subagent still runs: it keeps counting.
    send("stop-background-subagent.json", "Stop");
    w.expect("background subagent", |m| {
        m["type"] == "session-updated"
            && m["session"]["state"] == "done"
            && m["session"]["activity"]["subagentsRunning"] == 1
    });
    let s = env.list();
    assert_eq!(s["sessions"][0]["activity"]["subagentsRunning"], 1);
    assert_eq!(s["sessions"][0]["activity"]["tokens"]["output"], 577);
}
